//! What an agent here, or the person at this machine, says about a hand-off. The move comes from
//! the typed step and from who asks, never from a text.

use serde_json::{Value, json};
use sw_model::handoff::{NotAllowed, Standing, Step, after};
use sw_protocol::agent::AgentName;

use super::Daemon;
use super::hand::Saying;
use super::hand_offer::NO_NAME;
use crate::hand::text::{Content, Said};
use crate::ipc::SayIn;

const NOT_ALLOWED_HERE: &str = "not taken: your user has not let their own machines hand work over to this one. Tell them about the offer; `sw-mcp pad trust-own-devices`, run by them here, allows it";

fn filled(text: Option<String>) -> Option<String> {
    text.filter(|t| !t.trim().is_empty())
}

fn kept(all: Vec<String>) -> Vec<String> {
    all.into_iter().filter(|t| !t.trim().is_empty()).collect()
}

/// The steps somebody says; the others are the machines' own.
fn said_step(name: &str) -> Result<Step, String> {
    let steps = || Step::ALL.iter().filter(|s| s.is_move());
    let step = steps().find(|s| s.name() == name).copied();
    step.ok_or_else(|| {
        let names: Vec<&str> = steps().map(|s| s.name()).collect();
        format!("{name:?} is not a step; say one of {}", names.join(", "))
    })
}

fn complete(step: Step, said: &Said) -> Result<(), String> {
    if step == Step::Finished && said.seen.is_empty() {
        return Err("a report needs at least one thing you observed, in `seen` (a command with its output, or file:line). If you only suppose it, say so in `guessed` and go and look first".into());
    }
    let why = match step {
        Step::Declined => "why, in `text`: not now, or no",
        Step::Asks(_) => "your question, in `text`",
        Step::Answered => "the answer, in `text`",
        Step::SentBack => "what is missing, in `text`",
        _ => return Ok(()),
    };
    let there = said.text.is_some();
    there.then_some(()).ok_or_else(|| format!("say {why}"))
}

/// Whether the person typed yes to what stands now. This stops an agent that slips, or is talked
/// into answering for its user. It does not stop a program that fakes a terminal or writes this
/// field itself: agent and person run as the same user, so nothing here can tell them apart.
fn confirmed(turn: Option<u32>, now: u32) -> Result<(), String> {
    match turn {
        None => Err("that is for your user to say, who confirms it at a terminal: `sw-mcp hand say <hand> answered --text \"…\"`, or `cancelled`. An agent says which it is (`--as <name>`)".into()),
        Some(t) if t != now => {
            Err("not taken: it moved on after you were shown it; look at it again".into())
        }
        Some(_) => Ok(()),
    }
}

impl Daemon {
    pub(super) fn hand_say(&mut self, who: Option<AgentName>, i: SayIn) -> Result<Value, String> {
        let step = said_step(&i.step)?;
        let now = self.hand.ledger.standing(&i.hand);
        let now = now.ok_or("no hand-off of that name is known here; see handoff_list")?;
        // Without a name it is the person who speaks, and a person answers or cancels.
        if who.is_none() && !matches!(step, Step::Answered | Step::Cancelled) {
            return Err(NO_NAME.into());
        }
        if who.is_none() {
            confirmed(i.confirmed_turn, now.turn)?;
        }
        let said = Said {
            text: filled(i.text),
            seen: kept(i.seen),
            guessed: kept(i.guessed),
            spent: filled(i.spent),
            machine: None,
        };
        self.may_say(&now, who.as_ref(), step)?;
        complete(step, &said)?;
        let content = Content::Said(said);
        self.fits(&i.hand, who.as_ref(), step, &content)?;
        let by = who.as_ref();
        self.hand_speak(&i.hand, Saying { by, step, content })?;
        let now = self.hand.ledger.standing(&i.hand);
        let state = now.map(|s| s.state.name());
        Ok(
            json!({ "hand": i.hand, "state": state, "sent": if self.online { "yes" } else { "once this machine is connected" } }),
        )
    }

    fn may_say(&self, now: &Standing, who: Option<&AgentName>, step: Step) -> Result<(), String> {
        let own = self.own_kid();
        let by = now.actor(&own, who.map(AgentName::as_str), step);
        let between = || {
            let name = |p: &sw_model::handoff::Party| {
                format!("{}/{}", self.machine_name(&p.machine), p.agent)
            };
            format!(
                "{} offered it to {}",
                name(&now.offered_by),
                name(&now.offered_to)
            )
        };
        let by = by.ok_or_else(|| format!("that hand-off is not yours: {}", between()))?;
        after(now.state, by, step).map_err(|e| match e {
            NotAllowed::NotYours if step == Step::Answered => {
                "that question is for your user, and only they answer it: in a terminal, with `sw-mcp hand say <hand> answered --text \"…\"`".to_owned()
            }
            NotAllowed::NotYours => format!("{} is not yours to say: {}", step.name(), between()),
            NotAllowed::NotNow => format!("not now: it is {}", now.state.name()),
        })?;
        if step == Step::Taken {
            if !self.pad.own_handoffs {
                return Err(NOT_ALLOWED_HERE.into());
            }
            self.hand_room()?;
        }
        Ok(())
    }
}
