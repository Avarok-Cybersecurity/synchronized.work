//! What another of this Person's machines says about a hand-off, and what this one answers by
//! itself: that an offer arrived and who listens for it, that no place is free, that it is there.

use sw_model::handoff::clock::has_room;
use sw_model::handoff::{Standing, State, Step};

use super::hand::Saying;
use super::pad_ack::Answer;
use super::{Daemon, now_ms};
use crate::hand::ledger::Event;
use crate::hand::news::{News, Whom};
use crate::hand::text::{Content, Listens, Message, Report, Said};
use crate::pad::state::{DeviceKind, Received};

/// A waiter re-arms well within this, so whoever waited so recently still listens.
const LISTENS_MS: u64 = 5_000;
/// Added to the reason when this machine declines.
const NO_SECTION: &str =
    "not now: this machine takes no hand-offs; its config.toml has no [handoff] section";

impl Daemon {
    /// Takes the note `id` if it speaks of a hand-off; `None` for any other, which is shown as
    /// the note it is.
    pub(super) fn hand_in(&mut self, id: &str, note: &Received) -> Option<Result<(), String>> {
        let own = note.from.device_kind == Some(DeviceKind::Machine)
            && note.project == self.own_project();
        let message = own.then(|| Message::of(&note.body, &note.refs))??;
        if let Content::Brief(b) = &message.content {
            let for_me =
                b.for_machine == self.own_kid() && note.for_agents == [b.for_agent.clone()];
            note.from_agent.as_ref().filter(|_| for_me)?;
        }
        let machine = note.from.kid.clone()?;
        Some(self.hand_heard(machine, note, message).map(|()| {
            // Nobody has to acknowledge it by hand; the node keeps it until somebody does.
            match self.signed_ack(note, id, &Answer::default(), &[]) {
                Ok((_, bytes)) => self.send(bytes),
                Err(e) => log::warn!("acknowledging a hand-off's note: {e}"),
            }
        }))
    }

    fn hand_heard(&mut self, machine: String, note: &Received, m: Message) -> Result<(), String> {
        let ledger = &mut self.hand.ledger;
        let known = ledger.hands.contains_key(&m.hand);
        let going = |s: Option<Standing>| s.is_none_or(|s| s.state.is_open());
        let open = ledger.hands.iter().filter(|(n, h)| going(h.standing(n)));
        if !known && open.count() >= self.config.rate.pending_max as usize {
            return Err("too many hand-offs are open here".into());
        }
        let event = Event {
            machine,
            agent: note.from_agent.clone(),
            step: m.step,
            turn: m.turn,
            at: m.at,
            content: m.content,
        };
        if ledger.add(&m.hand, event)?.is_some() {
            self.hand_settle(&m.hand);
        }
        Ok(())
    }

    /// Answers what this machine can answer itself; whether it did.
    pub(super) fn hand_reply(&mut self, hand: &str, now: &Standing) -> bool {
        if now.offered_to.machine != self.own_kid() {
            return false;
        }
        let offered = now.state == State::Offered && now.arrived.is_none();
        let (step, said) = if offered && let Err(full) = self.hand_room() {
            let text = Some(full);
            (
                Step::Declined,
                Said {
                    text,
                    ..Said::default()
                },
            )
        } else if offered {
            self.note_listeners(now_ms());
            let (listens, looked_ms) = self.listens(&now.offered_to.agent);
            let machine = Some(Report::Arrived { listens, looked_ms });
            (
                Step::Arrived,
                Said {
                    machine,
                    ..Said::default()
                },
            )
        } else if let Some(ping) = now.ping.clone() {
            let machine = Some(Report::Here { ping });
            (
                Step::Here,
                Said {
                    machine,
                    ..Said::default()
                },
            )
        } else {
            return false;
        };
        match self.hand_speak(hand, Saying::machine(step, said)) {
            Ok(()) => true,
            Err(e) => {
                log::error!("answering a hand-off: {e}");
                false
            }
        }
    }

    /// Whether one more hand-off can be worked on here; if not, why.
    pub(super) fn hand_room(&self) -> Result<(), String> {
        let limits = self.config.handoff.ok_or(NO_SECTION)?;
        let held = self.hand.ledger.held_by(&self.own_kid());
        if has_room(held, limits.working_max as usize) {
            return Ok(());
        }
        let most = limits.working_max;
        Err(format!(
            "not now: {held} of {most} hand-offs are being worked on on this machine"
        ))
    }

    /// Who listens here for the agent `name`, and when it last looked itself.
    pub(super) fn listens(&self, name: &str) -> (Listens, Option<u64>) {
        let last = self.hand.listened.get(name);
        let listens = if last.is_some_and(|at| at + LISTENS_MS > now_ms()) {
            Listens::AtOnce
        } else if self.here.names(now_ms()).contains(name) {
            Listens::WhenItLooks
        } else {
            Listens::NotRunning
        };
        (listens, self.hand.ledger.acted.get(name).copied())
    }

    /// Remembers under which names somebody waits for events now.
    pub(super) fn note_listeners(&mut self, now: u64) {
        for w in &self.pad_waiters {
            let known = || self.here.name_of(w.agent.as_ref()?, now);
            if let Some(name) = w.name.clone().or_else(known) {
                self.hand.listened.insert(name.to_string(), now);
            }
        }
    }

    /// The machine `kid` was signed out: whatever was between it and this one is over.
    pub(super) fn end_hands_with(&mut self, kid: &str) {
        let hands = self.hand.ledger.all();
        let with: Vec<(String, Standing)> = hands
            .filter(|(_, _, s)| {
                [&s.offered_by, &s.offered_to]
                    .iter()
                    .any(|p| p.machine == kid)
            })
            .map(|(name, _, s)| (name.clone(), s))
            .collect();
        for (hand, now) in with {
            if now.state.is_open() {
                let to = Whom {
                    offerer: true,
                    taker: true,
                };
                self.hand_notify(&hand, &now, to, News::SignedOut, None);
            }
            self.pad.offer_over(&hand);
            self.hand.ledger.hands.remove(&hand);
        }
        self.save_hands();
        self.hold_files();
    }
}
