//! What this Device hears from the agents in each checkout, and the reports it sends on the shown
//! ones ([`super::show`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sw_model::Lane;
use sw_protocol::payload::{Payload, ProgressEvent, ProgressItem, StatusUpdate, limits};

use super::{Daemon, now_ms};
use crate::shown::{Activity, Counts, ShownAs, Working, agent_name};

/// A checkout's report goes out at most this often.
const SPACING_MS: u64 = 5_000;

#[derive(Debug, Default)]
struct Heard {
    counts: BTreeMap<String, Counts>,
    last_ms: Option<u64>,
}

#[derive(Debug)]
pub(super) struct Sent {
    at: u64,
    lane: Lane,
    pub(super) line: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct ShowDesk {
    /// By repository.
    heard: BTreeMap<String, Heard>,
    /// By Task.
    pub(super) sent: BTreeMap<String, Sent>,
    /// Tasks whose last line at the node holds more than may be shown now.
    pub(super) rewrite: BTreeSet<String>,
}

impl ShowDesk {
    /// `idle`: nobody worked in `repo` until now, so what was counted there is of the past.
    pub(super) fn announced(&mut self, repo: &str, idle: bool, now: u64) {
        let heard = self.heard.entry(repo.to_owned()).or_default();
        if idle {
            heard.counts.clear();
        }
        heard.last_ms = Some(now);
    }
}

/// `text`, cut to what a progress line may hold.
fn bounded(mut text: String) -> String {
    let mut end = text.len().min(limits::PROGRESS_BODY_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

impl Daemon {
    /// Something was heard from `agent`, in the checkout it announced.
    pub(super) fn show_activity_of(&mut self, agent: &str) {
        if let Some(repo) = self.repo_of(agent) {
            self.work.show.announced(&repo, false, now_ms());
        }
    }

    fn repo_of(&self, agent: &str) -> Option<String> {
        let mut mine = self.work.state.mine();
        mine.find(|m| m.work.agent == agent)
            .map(|m| m.work.repo.clone())
    }

    pub(super) fn count(&mut self, agent: &str, done: u32, total: u32) -> Result<Value, String> {
        let counts = Counts::new(done, total)?;
        let repo = self.repo_of(agent).ok_or("announce your work first")?;
        self.show_activity_of(agent);
        let shown = self.projects.projects.values();
        let shown = shown.filter(|k| k.shown.contains_key(&repo)).count();
        let heard = self.work.show.heard.entry(repo).or_default();
        heard.counts.insert(agent.to_owned(), counts);
        Ok(json!({ "done": done, "total": total, "shown_in_projects": shown }))
    }

    fn activity(&self, repo: &str) -> Activity {
        let here = self.work.state.mine().filter(|m| m.work.repo == repo);
        let working = here
            .map(|m| Working {
                agent: m.work.agent.clone(),
                branch: m.work.branch.clone(),
                summary: m.work.summary.clone(),
            })
            .collect();
        let heard = self.work.show.heard.get(repo);
        Activity {
            working,
            counts: heard.map(|h| h.counts.clone()).unwrap_or_default(),
            last_ms: heard.and_then(|h| h.last_ms),
        }
    }

    /// Reports each shown checkout whose state or line changed.
    pub(super) fn show_tick(&mut self, now: u64) {
        let projects = self.projects.projects.values();
        let shown: Vec<(String, ShownAs)> = projects
            .flat_map(|k| k.shown.iter().map(|(r, s)| (r.clone(), s.clone())))
            .collect();
        for (repo, shown) in shown {
            if let Err(e) = self.show_report(&repo, &shown, now) {
                log::warn!("reporting on \"{}\": {e}", shown.label);
            }
        }
    }

    fn show_report(&mut self, repo: &str, shown: &ShownAs, now: u64) -> Result<(), String> {
        let activity = self.activity(repo);
        let desk = &self.work.show;
        // After a start nothing was heard yet: the node's last line says more, unless it says
        // more than it may.
        let speaks = activity.last_ms.is_some() || desk.rewrite.contains(&shown.task);
        let line = speaks.then(|| bounded(activity.line(shown)));
        let lane = activity.lane();
        let sent = desk.sent.get(&shown.task);
        if sent.is_some_and(|s| now < s.at + SPACING_MS || (s.lane == lane && s.line == line)) {
            return Ok(());
        }
        let status_due = sent.is_none_or(|s| s.lane != lane);
        let line_due = sent.is_none_or(|s| s.line != line);
        let agent_id = agent_name(&self.config.device_slug, &shown.task);
        if status_due {
            let status = Payload::StatusUpdate(StatusUpdate {
                agent_id: agent_id.clone(),
                task_id: shown.task.clone(),
                lane,
                blockers: Vec::new(),
                harness: format!("{:?}", self.config.harness).to_ascii_lowercase(),
            });
            let (bytes, _) = self.signed(status)?;
            self.send(bytes);
        }
        if let Some(body) = line.clone().filter(|_| line_due) {
            let item = ProgressItem {
                at: now,
                kind: "progress".into(),
                body,
            };
            let events = vec![item];
            let (bytes, _) =
                self.signed(Payload::ProgressEvent(ProgressEvent { agent_id, events }))?;
            self.send(bytes);
            self.work.show.rewrite.remove(&shown.task);
        }
        let sent = Sent {
            at: now,
            lane,
            line,
        };
        self.work.show.sent.insert(shown.task.clone(), sent);
        Ok(())
    }
}
