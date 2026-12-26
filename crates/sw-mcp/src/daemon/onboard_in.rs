//! What the node answers the onboarding path: receipts (which complete or refuse a waiting
//! request), the `JOIN_PENDING` list, and the `NOTIFY`s that wake an agent — a join request
//! for its owner, an admission for both sides.

use data_encoding::HEXLOWER;
use serde_json::{Value, json};
use sw_protocol::payload::{JoinPending, Notify, PadReceipt, PendingJoin};

use super::members::Shown;
use super::onboard::{Awaited, OnboardWait};
use super::{Daemon, now_ms};
use crate::home::{read_private, write_private};
use crate::ipc::Reply;
use crate::pad::state::EventKind;
use crate::projects::{Known, Projects};

pub(super) fn load_projects(home: &crate::home::Home) -> Result<Projects, String> {
    match read_private(&home.projects()).map_err(|e| e.to_string())? {
        Some(bytes) => Projects::from_json(&bytes),
        None => Ok(Projects::default()),
    }
}

/// What a request changes here once the node has stored its writes.
pub(crate) enum Record {
    Project(String, Box<Known>),
    Shown(super::show::Change),
}

/// Somebody else's invite must not turn a project into theirs.
pub(super) const OTHER_OWNER: &str =
    "this invite is for a project you know under another owner; do not use it";

impl Daemon {
    /// What the user joined or made. Another Device may have named another owner meanwhile.
    fn record_project(&mut self, id: &str, known: Known) -> Result<(), String> {
        let (me, pad) = (self.own_id(), &self.pad);
        let gone = |id: &str, kid: &str| pad.is_gone(&me, id, kid);
        if !self.projects.record(id, known, &me, &gone) {
            return Err(OTHER_OWNER.into());
        }
        self.save_projects();
        Ok(())
    }

    pub(super) fn save_projects(&self) {
        if let Err(e) = self.write_projects() {
            log::error!("saving projects.json: {e}");
        }
    }

    fn write_projects(&self) -> Result<(), String> {
        let bytes = self.projects.to_json()?;
        write_private(&self.home.projects(), &bytes).map_err(|e| e.to_string())
    }

    /// What the user just decided is on disk; if not, they must know that it will not last.
    pub(super) fn saved(&self) -> Result<(), String> {
        self.write_projects().and(self.write_pad()).map_err(|e| {
            format!("it holds until the daemon stops, but could not be saved: {e}; make room and do it again")
        })
    }

    pub(super) fn project_list(&self) -> Value {
        json!({ "projects": self.projects.projects })
    }

    /// A receipt for one of the onboarding path's writes; `false` if it is not one of them.
    pub(super) fn onboard_receipt(&mut self, r: &PadReceipt) -> bool {
        let id = HEXLOWER.encode(&r.id);
        let Some(at) = self
            .onboard
            .iter()
            .position(|w| matches!(&w.awaited, Awaited::Receipts { ids, .. } if ids.contains(&id)))
        else {
            return false;
        };
        let mut wait = self.onboard.remove(at);
        if !r.stored {
            let why = r.reason.clone().unwrap_or_default();
            log::warn!("the node refused {id} (typ {}): {why}", r.typ);
            let _ = wait
                .reply
                .send(Reply::Error(format!("the node refused it: {why}")));
            return true;
        }
        if let Awaited::Receipts {
            ids,
            answer,
            record,
        } = &mut wait.awaited
        {
            ids.retain(|i| *i != id);
            if !ids.is_empty() {
                self.onboard.insert(at, wait);
                return true;
            }
            if answer["this_device"] == json!(true) {
                self.onboard.insert(at, wait);
                self.erase_self();
                return true;
            }
            // A link code is bound to the session's latest subscription: had the asked-for
            // project's SUBSCRIBE been refused, the node would name another one here.
            if r.typ == 16 && answer["project"] != json!(r.project) {
                let why = format!(
                    "the node bound the code to {:?}, not to this project; are you a member of it?",
                    r.project
                );
                let _ = wait.reply.send(Reply::Error(why));
                return true;
            }
            let recorded = match record.take() {
                Some(Record::Project(project, known)) => self.record_project(&project, *known),
                Some(Record::Shown(change)) => self.record_shown(change),
                None => Ok(()),
            };
            let _ = wait.reply.send(match recorded {
                Ok(()) => Reply::Ok(answer.take()),
                Err(e) => Reply::Error(e),
            });
        }
        true
    }

    fn remember_shown<'a>(&mut self, requests: impl Iterator<Item = &'a PendingJoin>) {
        let me = self.own_id();
        for r in requests {
            let owns = |k: &Known| k.owner.is_empty() || k.owner == me;
            let known = self.projects.projects.get(&r.project);
            let joins = r.task_id == r.project && known.is_none_or(owns);
            let now = Shown {
                project: joins.then(|| r.project.clone()),
                person: r.person.as_str().to_owned(),
                disputed: false,
            };
            let id = HEXLOWER.encode(&r.request_id);
            let held = self
                .membership
                .shown
                .entry(id)
                .or_insert_with(|| now.clone());
            held.disputed |= (&held.project, &held.person) != (&now.project, &now.person);
        }
    }

    pub(super) fn on_join_pending(&mut self, j: JoinPending) {
        let waiting =
            |w: &OnboardWait| matches!(&w.awaited, Awaited::Pending(p) if *p == j.project);
        // Only what the user is about to be shown is remembered, and only their answer to it.
        if !self.onboard.iter().any(waiting) {
            return log::debug!("ignored a list of join requests nobody asked for");
        }
        self.remember_shown(j.requests.iter().flatten());
        let project = j.project.clone();
        let requests: Vec<Value> = j
            .requests
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let words = super::onboard::words(r.person.as_str());
                json!({ "request_id": HEXLOWER.encode(&r.request_id), "project": r.project,
                    "project_name": self.projects.name_of(&r.project), "task_id": r.task_id,
                    "person": r.person.as_str(), "display_as_the_node_reports": crate::frame::sanitize(&r.display),
                    "fingerprint": words, "at": r.at })
            })
            .collect();
        let answer = json!({ "requests": requests,
            "answer_with": "sw-mcp join accept <request_id> | sw-mcp join refuse <request_id>" });
        for wait in std::mem::take(&mut self.onboard) {
            if matches!(&wait.awaited, Awaited::Pending(p) if *p == project) {
                let _ = wait.reply.send(Reply::Ok(answer.clone()));
            } else {
                self.onboard.push(wait);
            }
        }
    }

    /// A join request for this Person's project, or an admission, wakes its agents.
    pub(super) fn on_notify(&mut self, n: &Notify) {
        let kind = match n.kind.as_str() {
            "join_requested" => EventKind::JoinRequested,
            "person_joined_task" => EventKind::Joined,
            _ => return,
        };
        let id = HEXLOWER.encode(&n.event_id);
        // A project's title is its id: show the name this Device knows it by.
        let name = self
            .projects
            .name_of(&n.subject)
            .unwrap_or(&n.subject)
            .to_owned();
        let text = crate::frame::sanitize(&n.text.replace(&n.subject, &name));
        let exp = now_ms() + sw_protocol::payload::pad::pad_limits::LIFETIME_MS;
        self.pad.notice_in(kind, &id, &name, &text, exp);
        self.save_pad();
        self.wake_pad();
    }

    /// Answers every onboarding request whose time is up.
    pub(super) fn expire_onboard(&mut self) {
        let now = now_ms();
        let (late, live): (Vec<OnboardWait>, Vec<OnboardWait>) = std::mem::take(&mut self.onboard)
            .into_iter()
            .partition(|w| now >= w.deadline_ms);
        self.onboard = live;
        let leaves = |w: &OnboardWait| matches!(&w.awaited, Awaited::Receipts { answer, .. } if answer["this_device"] == json!(true));
        if late.iter().any(leaves) {
            // The node's silence does not keep a machine signed in that its user gave up.
            self.onboard.extend(late);
            return self.erase_self();
        }
        for w in late {
            let _ = w
                .reply
                .send(Reply::Error("the node did not answer in time".into()));
        }
    }
}
