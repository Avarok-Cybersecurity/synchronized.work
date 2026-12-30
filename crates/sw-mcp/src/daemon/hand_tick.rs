//! What time does to hand-offs: the other machine is asked whether it is there, silence is told,
//! and the files of a job are held for as long as it is worked on. Also when each agent here last
//! did something itself. That a program renews a name or an announcement is no sign of life.

use serde_json::{Value, json};
use sw_model::handoff::clock::{Due, Limits, due, quiet_since};
use sw_model::handoff::{Standing, Step};
use sw_model::work::Work;
use sw_model::work::work_limits::SUMMARY_BYTES;
use sw_protocol::agent::AgentName;

use super::hand::{KEEP_MS, Saying};
use super::{Daemon, now_ms};
use crate::frame::sanitize_bounded;
use crate::hand::ledger::Hand;
use crate::hand::news::{Whom, told_when};
use crate::hand::text::{Report, Said};
use crate::hand::when::utc;
use crate::ipc::Request;
use crate::work::state::Mine;

/// How often the times agents last did something are written down.
const SAVE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * 60 * 1000;

impl Daemon {
    /// An agent asks something itself: it is at work. Waiting for events is what its program does.
    pub(super) fn asked_by(&mut self, who: Option<&AgentName>, request: &Request) {
        if let Some(name) = who
            && !matches!(request, Request::PadWait { .. })
        {
            self.acted(name.as_str());
        }
    }

    fn acted(&mut self, name: &str) {
        self.hand.ledger.acted.insert(name.to_owned(), now_ms());
        self.hand.unsaved = true;
    }

    pub(super) fn acted_in(
        &mut self,
        who: Option<AgentName>,
        cwd: String,
    ) -> Result<Value, String> {
        let name = who.ok_or("who acted?")?.to_string();
        self.hand.cwds.insert(name, cwd);
        Ok(json!({ "noted": true }))
    }

    /// A hook of the one session in `cwd` ran: that is its agent at work, too.
    pub(super) fn hook_ran(&mut self, cwd: &str) {
        let here = self.names_here();
        self.hand.cwds.retain(|name, _| here.contains(name));
        let there = self.hand.cwds.iter().filter(|(_, c)| *c == cwd);
        let there: Vec<String> = there.map(|(name, _)| name.clone()).collect();
        if let [only] = there.as_slice() {
            self.acted(only);
        }
    }

    pub(super) fn hand_due(&self, h: &Hand, s: &Standing, now: u64) -> Vec<Due> {
        let (Some(c), Some(b)) = (self.config.handoff, h.brief(s)) else {
            return Vec::new();
        };
        if s.offered_by.machine != self.own_kid() {
            return Vec::new();
        }
        let limits = Limits {
            answer_by: b.answer_by_ms,
            quiet_ms: b.quiet_ms(),
            no_answer_ms: c.no_answer_s.saturating_mul(1000),
            remind_ms: c.remind_hours.saturating_mul(HOUR_MS),
        };
        due(
            s,
            limits,
            self.online.then_some(self.hand.connected_ms),
            now,
        )
    }

    /// The report that whoever took it is quiet, unless it was made already.
    fn quiet_now(&self, h: &Hand, s: &Standing, now: u64) -> Option<Report> {
        if s.offered_to.machine != self.own_kid() {
            return None;
        }
        let agent = &s.offered_to.agent;
        let acted = self.hand.ledger.acted.get(agent).copied();
        let since_ms = quiet_since(s, acted, h.brief(s)?.quiet_ms(), now)?;
        let said = h.facts.values().filter(|e| e.turn == s.turn);
        let mut said = said.filter_map(|e| e.said()?.machine.as_ref());
        let told = said.any(|r| matches!(r, Report::Quiet { since_ms: s, .. } if *s == since_ms));
        (!told).then(|| Report::Quiet {
            since_ms,
            session_open: self.here.names(now).contains(agent),
        })
    }

    pub(super) fn hand_tick(&mut self, now: u64) {
        let mut say = Vec::new();
        let mut tell = Vec::new();
        for (name, h, s) in self.hand.ledger.all().filter(|(_, _, s)| s.state.is_open()) {
            for d in self.hand_due(h, &s, now) {
                match told_when(d) {
                    Some((news, key)) if !h.told.contains(&key) => {
                        tell.push((name.clone(), s.clone(), news, key));
                    }
                    Some(_) => {}
                    None => say.push((name.clone(), Step::Ping, None)),
                }
            }
            let quiet = self.quiet_now(h, &s, now);
            say.extend(quiet.map(|q| (name.clone(), Step::Quiet, Some(q))));
        }
        let told = !tell.is_empty();
        for (hand, standing, news, key) in tell {
            let to = Whom {
                offerer: true,
                taker: false,
            };
            self.hand_notify(&hand, &standing, to, news, None);
            self.hand_told(&hand, key);
        }
        if told {
            self.save_pad();
        }
        for (hand, step, machine) in say {
            let said = Said {
                machine,
                ..Said::default()
            };
            if let Err(e) = self.hand_speak(&hand, Saying::machine(step, said)) {
                log::error!("a hand-off's {}: {e}", step.name());
            }
        }
        let forgot = self.hand.ledger.prune(now, KEEP_MS);
        let stamps = self.hand.unsaved && now >= self.hand.saved_ms + SAVE_MS;
        if told || forgot || stamps {
            self.save_hands();
        }
        self.hold_files();
        self.hand_flush();
    }

    /// Announces the files of each job worked on here, for whoever took it. They are read from
    /// the ledger every time, so they are free the moment the job is over.
    pub(super) fn hold_files(&mut self) {
        let (own, now) = (self.own_kid(), now_ms());
        let held = self.hand.ledger.all();
        let held = held.filter(|(_, _, s)| s.offered_to.machine == own && s.state.is_held());
        let held: Vec<Mine> = held
            .filter_map(|(_, h, s)| {
                let b = h.brief(&s)?;
                let agent = &s.offered_to.agent;
                let repo = b.repo.clone().filter(|_| !b.files.is_empty())?;
                let acted = self.hand.ledger.acted.get(agent).copied();
                let quiet = quiet_since(&s, acted, b.quiet_ms(), now);
                let quiet = quiet.map(|at| format!("quiet since {} · ", utc(at)));
                let summary = format!("{}hand-off: {}", quiet.unwrap_or_default(), b.goal);
                let session = self.here.id_of(agent, now);
                Some(Mine {
                    work: Work {
                        agent: session.unwrap_or(agent).clone(),
                        repo,
                        branch: None,
                        files: b.files.clone(),
                        summary: sanitize_bounded(&summary, SUMMARY_BYTES),
                    },
                    since: s.since,
                    until: u64::MAX,
                })
            })
            .collect();
        self.work.state.hold(held);
    }
}
