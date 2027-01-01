//! Offering a job to one agent on one of this Person's machines, this one too.

use serde_json::{Value, json};
use sw_model::handoff::Step;
use sw_model::work::{Closeness, Work, overlap};
use sw_protocol::agent::AgentName;

use super::apps::is_app;
use super::devices::kid;
use super::hand::Saying;
use super::{Daemon, now_ms};
use crate::hand::ledger::{Event, name_for};
use crate::hand::text::{Brief, Content, Listens, Report};
use crate::hand::when::utc;
use crate::hand::words::seen_when;
use crate::ipc::OfferIn;

/// Seconds a brief may name: the longest a note lives.
const SECONDS_MAX: u64 = super::hand::KEEP_MS / 1000;
pub(super) const NO_NAME: &str =
    "say which agent you are: `sw-mcp hand --as <name> …`; the answers go to that name";
const NO_SECTION: &str = "this machine makes no hand-offs: its config.toml has no [handoff] section. Your user can turn it on there (the README's part on hand-offs says how) and restart the daemon";

impl Daemon {
    pub(super) fn hand_offer(
        &mut self,
        who: Option<AgentName>,
        i: OfferIn,
    ) -> Result<Value, String> {
        let me = who.ok_or(NO_NAME)?;
        let limits = self.config.handoff.ok_or(NO_SECTION)?;
        if !self.online || self.own_roster().is_empty() {
            return Err("not connected to the node; try again shortly".into());
        }
        let (machine, agent) = self.hand_target(&i.to, &me)?;
        let usual = limits.quiet_minutes.saturating_mul(60);
        let quiet_s = i.quiet_s.unwrap_or(usual);
        for (what, s) in [("time to answer", i.answer_by_s), ("quiet time", quiet_s)] {
            if !(1..=SECONDS_MAX).contains(&s) {
                let days = SECONDS_MAX / 86_400;
                return Err(format!(
                    "the {what} is more than nothing and at most {days} days"
                ));
            }
        }
        let some = |t: Option<String>| t.filter(|t| !t.trim().is_empty());
        let now = now_ms();
        let brief = Brief {
            goal: some(Some(i.goal)).ok_or("say what the job is, in `goal`")?,
            known: some(i.known),
            repo: i.repo,
            files: i.files,
            limits: some(i.limits),
            not_to_touch: some(i.not_to_touch),
            done_means: some(Some(i.done_means)).ok_or("say when it is done, in `done_means`")?,
            answer_by_ms: now + i.answer_by_s * 1000,
            quiet_s,
            for_machine: machine,
            for_agent: agent.to_string(),
        };
        self.not_my_files(&me, &brief)?;
        let hand = name_for(&self.own_kid(), self.entropy.array());
        let content = Content::Brief(brief);
        self.fits(&hand, Some(&me), Step::Offered, &content)?;
        self.hand_speak(
            &hand,
            Saying {
                by: Some(&me),
                step: Step::Offered,
                content,
            },
        )?;
        self.offered(&hand, &i.to)
    }

    /// The machine (by its key) and the agent that `to` names.
    fn hand_target(&self, to: &str, me: &AgentName) -> Result<(String, AgentName), String> {
        let (machine, agent) = to
            .split_once('/')
            .ok_or("a job is for one agent: `machine/agent`, as in dgx/claude")?;
        let agent: AgentName = agent.parse()?;
        let key = self.device_named(machine)?;
        let there = self.own_roster().iter().find(|d| kid(d) == key);
        let there = there.ok_or_else(|| format!("the node does not list {machine:?} now"))?;
        if is_app(there) {
            return Err(format!("{machine} is the app; no agent runs on it"));
        }
        if key == self.own_kid() && agent == *me {
            return Err(format!("{to} is you"));
        }
        Ok((key, agent))
    }

    /// Refuses to give away files that the agent itself has announced.
    fn not_my_files(&self, me: &AgentName, b: &Brief) -> Result<(), String> {
        let Some(repo) = b.repo.clone().filter(|_| !b.files.is_empty()) else {
            return Ok(());
        };
        let session = self.here.id_of(me.as_str(), now_ms());
        let job = Work {
            agent: String::new(),
            repo,
            branch: None,
            files: b.files.clone(),
            summary: String::new(),
        };
        let mine = self.work.state.mine();
        let mut mine =
            mine.filter(|m| m.work.agent == me.as_str() || Some(&m.work.agent) == session);
        let shared =
            mine.find_map(|m| overlap(&job, &m.work).filter(|o| o.closeness == Closeness::Files));
        shared.map_or(Ok(()), |o| {
            Err(format!(
                "not offered: you announced work on {} yourself. Release it first (work_release), or announce your work again without it",
                o.files.join(", ")
            ))
        })
    }

    /// Refuses what must not or cannot be sent, before it becomes a fact.
    pub(super) fn fits(
        &self,
        hand: &str,
        by: Option<&AgentName>,
        step: Step,
        content: &Content,
    ) -> Result<(), String> {
        content.check()?;
        let event = Event {
            machine: self.own_kid(),
            agent: by.map(ToString::to_string),
            step,
            turn: 0,
            at: now_ms(),
            content: content.clone(),
        };
        self.hand_text(hand, &event).map(drop)
    }

    fn offered(&self, hand: &str, to: &str) -> Result<Value, String> {
        let ledger = &self.hand.ledger;
        let now = ledger.standing(hand).ok_or("the offer was not kept")?;
        let said = |id: &String| ledger.hands.get(hand)?.facts.get(id)?.said().cloned();
        let last = now.moves.last().and_then(said);
        let why = last.and_then(|s| s.text);
        let arrived = now.arrived.as_ref().and_then(said).and_then(|s| s.machine);
        let agent = &now.offered_to.agent;
        let then = match (why, arrived) {
            (Some(why), _) => format!("It was declined at once: {why}."),
            (None, Some(Report::Arrived { listens, looked_ms })) => {
                let mut said = format!("{}.", seen_when(listens, looked_ms, agent));
                if now.offered_to.machine == self.own_kid() && listens != Listens::AtOnce {
                    said.extend(self.rings(agent).map(|how| format!(" {how}")));
                }
                said
            }
            _ => "You are told if it does not arrive, or if nobody is shown it soon.".into(),
        };
        let until = ledger.hands.get(hand).and_then(|h| h.brief(&now));
        Ok(json!({
            "hand": hand, "offered_to": to, "state": now.state.name(), "then": then,
            "answer_by": until.map(|b| utc(b.answer_by_ms)),
            "next": "Go on with your own work. You are woken when it is taken, declined, finished, has a question or goes quiet; do not poll.",
        }))
    }
}
