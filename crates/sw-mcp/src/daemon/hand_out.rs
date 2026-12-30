//! Facts on their way to the other machine of a hand-off, as ordinary sealed notes, with a copy
//! for the person's app. What the node does not take is sent again: the order does not matter, and
//! a fact that arrives twice is one fact.

use sw_model::handoff::Step;
use sw_protocol::agent::AgentAt;
use sw_protocol::gate::BoundDevice;
use sw_protocol::payload::PadScope;

use super::devices::kid;
use super::hand::KEEP_MS;
use super::pad_seal::Outgoing;
use super::{Daemon, now_ms};
use crate::hand::ledger::{Event, Parcel};
use crate::hand::news::{News, Whom};
use crate::hand::text::Message;
use crate::hand::words::first_line;
use crate::pad::state::device_party;

/// When to try again what could not be sent: the node counts notes by the minute.
const AGAIN_MS: u64 = 60_000;
/// What the node says to notes that it takes a little later.
const LATER: [&str; 2] = ["RateLimited", "PendingFull"];

impl Daemon {
    /// Puts a fact said here on its way.
    pub(super) fn hand_dispatch(&mut self, hand: &str, fact: &str) {
        let Some(now) = self.hand.ledger.standing(hand) else {
            return;
        };
        let own = self.own_kid();
        let sides = [&now.offered_by.machine, &now.offered_to.machine];
        let other = sides.into_iter().find(|m| **m != own).cloned();
        if other.is_none() && self.own_apps().is_empty() {
            return;
        }
        self.hand.ledger.due.push_back(Parcel {
            hand: hand.to_owned(),
            fact: fact.to_owned(),
            to: other,
            not_before: 0,
        });
    }

    pub(super) fn hand_connected(&mut self, now: u64) {
        self.hand.connected_ms = now;
        // Whether the node has these is not known: its answer may have been lost.
        for (_, mut parcel) in std::mem::take(&mut self.hand.ledger.given) {
            parcel.not_before = now + AGAIN_MS;
            self.hand.ledger.due.push_back(parcel);
        }
    }

    pub(super) fn hand_flush(&mut self) {
        let now = now_ms();
        if !self.online || self.own_roster().is_empty() {
            return;
        }
        let ready = |p: &Parcel| p.not_before <= now;
        if !self.hand.ledger.due.iter().any(ready) {
            return;
        }
        for mut parcel in std::mem::take(&mut self.hand.ledger.due) {
            if !ready(&parcel) {
                self.hand.ledger.due.push_back(parcel);
                continue;
            }
            match self.hand_send(&parcel) {
                Ok(Some(note)) => drop(self.hand.ledger.given.insert(note, parcel)),
                Ok(None) => {}
                Err(e) => {
                    log::warn!("a hand-off's note waits: {e}");
                    parcel.not_before = now + AGAIN_MS;
                    self.hand.ledger.due.push_back(parcel);
                }
            }
        }
        self.save_hands();
    }

    /// Seals and sends one fact; the note's id, or `None` if there is nobody to send it to.
    fn hand_send(&mut self, p: &Parcel) -> Result<Option<String>, String> {
        let h = self.hand.ledger.hands.get(&p.hand);
        let event = h.and_then(|h| h.facts.get(&p.fact)).cloned();
        let (Some(event), Some(now)) = (event, self.hand.ledger.standing(&p.hand)) else {
            return Ok(None);
        };
        let mut devices: Vec<BoundDevice> = Vec::new();
        let mut agents = Vec::new();
        if let Some(to) = &p.to {
            if self.pad.signed_out.contains_key(to) {
                return Ok(None);
            }
            let there = self.own_roster().iter().find(|d| kid(d) == *to).cloned();
            let there = there.ok_or("the node does not list that machine now")?;
            let sides = [&now.offered_to, &now.offered_by];
            let agent = sides.into_iter().find(|s| s.machine == *to);
            let agent = agent.map(|s| s.agent.parse()).transpose()?;
            let key = sw_crypto::kid_of(&there.sign_pk);
            agents.extend(agent.map(|a| AgentAt::new(&there.name, &key, a)));
            devices.push(there);
        }
        let owed = devices.iter();
        let owed = owed
            .map(|d| device_party(d.id_fp.as_str(), d.cid))
            .collect();
        if !matches!(event.step, Step::Ping | Step::Here) {
            devices.extend(self.own_apps());
        }
        if devices.is_empty() {
            return Ok(None);
        }
        let text = self.hand_text(&p.hand, &event)?;
        let by = event.agent.as_deref().map(str::parse).transpose()?;
        let note = Outgoing {
            project: self.own_project(),
            scope: PadScope::All,
            to: Vec::new(),
            devices,
            owed,
            named: self.naming(&text, by.as_ref(), &agents),
            text,
            by,
        };
        let signed = self.signed_note(&note, KEEP_MS)?;
        // An sw-mcp from before hand-offs shows an offer as a note, whose answer is an ordinary
        // acknowledgement.
        if event.step == Step::Offered && p.to.is_some() {
            self.keep_sent(note, &signed);
        }
        self.send(signed.bytes);
        Ok(Some(signed.id))
    }

    pub(super) fn hand_text(
        &self,
        hand: &str,
        event: &Event,
    ) -> Result<sw_protocol::payload::PadText, String> {
        let device = self.machine_name(&event.machine);
        let about = first_line(hand, event.step, &device, event.agent.as_deref());
        let message = Message {
            hand: hand.to_owned(),
            step: event.step,
            turn: event.turn,
            at: event.at,
            content: event.content.clone(),
        };
        message.to_text(&about)
    }

    /// The node's answer about a note that carried a fact; `false` for any other note.
    pub(super) fn hand_receipt(&mut self, note: &str, stored: bool, reason: &str) -> bool {
        let Some(mut parcel) = self.hand.ledger.given.remove(note) else {
            return false;
        };
        let now = now_ms();
        if stored {
            self.hand
                .ledger
                .taken
                .insert(note.to_owned(), now + KEEP_MS);
            self.pad.receipt(note, true, String::new(), now);
        } else {
            self.pad.sent.remove(note);
            if !LATER.contains(&reason) {
                self.hand_not_sent(&parcel);
            }
            parcel.not_before = now + AGAIN_MS;
            self.hand.ledger.due.push_back(parcel);
        }
        self.save_hands();
        self.save_pad();
        self.wake_pad();
        true
    }

    /// Tells the agent that said it, once. It is tried again all the same.
    fn hand_not_sent(&mut self, p: &Parcel) {
        let h = self.hand.ledger.hands.get(&p.hand);
        let by = h.and_then(|h| h.facts.get(&p.fact)?.agent.clone());
        let (Some(by), Some(now)) = (by, self.hand.ledger.standing(&p.hand)) else {
            return;
        };
        if self.hand_told(&p.hand, format!("not_sent:{}", p.fact)) {
            let to = Whom {
                offerer: now.offered_by.machine == self.own_kid() && now.offered_by.agent == by,
                taker: now.offered_to.machine == self.own_kid() && now.offered_to.agent == by,
            };
            self.hand_notify(&p.hand, &now, to, News::NotSent, None);
        }
    }

    /// Whether an acknowledgement of `note` is only another machine's program saying that it has
    /// a hand-off's fact, which nobody is shown. An older program shows an offer as a note, and
    /// the answer its agent gives names that agent.
    pub(super) fn hand_had(&mut self, note: &str, wordless: bool) -> bool {
        let ledger = &self.hand.ledger;
        let ours = ledger.given.contains_key(note) || ledger.taken.contains_key(note);
        if ours && wordless {
            self.pad.sent.remove(note);
        }
        ours && !self.pad.sent.contains_key(note)
    }
}
