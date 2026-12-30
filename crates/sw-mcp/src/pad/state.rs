//! The Device's own scratchpad (pure): notes it received and verified, notes it sent and the
//! acks they got, the ids it has seen, the locally trusted senders, and the event log that
//! wakes agents. Only the adapter reads and writes `pad.json`; nothing here does I/O.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub use super::records::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadLimits {
    pub per_sender_per_min: usize,
    pub pending_max: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadReject {
    Duplicate,
    PendingFull,
    RateLimited,
    UnknownNote,
    NotATarget,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PadState {
    pub received: BTreeMap<String, Received>,
    pub sent: BTreeMap<String, Sent>,
    /// Note and ack ids already accepted, until their `exp`.
    pub seen: BTreeMap<String, u64>,
    pub events: Vec<EventRec>,
    pub next_cursor: u64,
    /// Locally trusted senders: `id_fp → label`.
    pub trusted: BTreeMap<String, String>,
    /// Acks this Device sent and the note each acknowledges, until the node's receipt.
    pub acks_out: BTreeMap<String, String>,
    /// Notes from this Person's own other Devices are hand-offs (`sw-mcp pad
    /// trust-own-devices`); otherwise they are data like anyone's.
    #[serde(default)]
    pub own_handoffs: bool,
    /// Every Device of this Person's ever seen, by `kid`; absent before the first.
    #[serde(default)]
    pub devices: Option<BTreeMap<String, OwnDevice>>,
    /// Signed-out Devices of this Person, by `kid`: nothing is sealed to them or read from
    /// them again, whatever the node lists.
    #[serde(default)]
    pub signed_out: BTreeMap<String, SignedOut>,
    /// Sign-outs ordered here that the node has not relayed back yet, sent again until it does.
    #[serde(default)]
    pub sign_outs_due: BTreeSet<String>,
    /// Other people's signed-out Devices, as `id_fp/kid`.
    #[serde(default)]
    pub others_signed_out: BTreeSet<String>,
}

impl PadState {
    /// Whether the Person `id_fp` signed their Device `kid` out; `me` is this one's Person.
    pub fn is_gone(&self, me: &str, id_fp: &str, kid: &str) -> bool {
        if id_fp == me {
            self.signed_out.contains_key(kid)
        } else {
            self.others_signed_out.contains(&format!("{id_fp}/{kid}"))
        }
    }

    pub(super) fn append(
        &mut self,
        kind: EventKind,
        note_id: &str,
        detail: Option<String>,
        exp: u64,
    ) -> u64 {
        self.next_cursor += 1;
        let cursor = self.next_cursor;
        self.events.push(EventRec {
            cursor,
            kind,
            note_id: note_id.to_owned(),
            detail,
            subject: None,
            agent: None,
            about: None,
            consumed: false,
            exp,
        });
        cursor
    }

    /// Accepts a verified, opened note; returns its event's cursor.
    pub fn note_in(&mut self, id: &str, r: Received, limits: PadLimits) -> Result<u64, PadReject> {
        if self.seen.contains_key(id) {
            return Err(PadReject::Duplicate);
        }
        let now = r.received_at;
        let pending = self
            .received
            .values()
            .filter(|n| n.from.id_fp == r.from.id_fp && !n.acked && n.exp > now)
            .count();
        if pending >= limits.pending_max {
            return Err(PadReject::PendingFull);
        }
        let recent = self
            .received
            .values()
            .filter(|n| n.from.id_fp == r.from.id_fp && now.saturating_sub(n.received_at) < 60_000)
            .count();
        if recent >= limits.per_sender_per_min {
            return Err(PadReject::RateLimited);
        }
        self.seen.insert(id.to_owned(), r.exp);
        let exp = r.exp;
        self.received.insert(id.to_owned(), r);
        Ok(self.append(EventKind::Note, id, None, exp))
    }

    /// Accepts a verified ack of a sent note, once per acker.
    pub fn ack_in(
        &mut self,
        ack_id: &str,
        note_id: &str,
        ack: AckRec,
        exp: u64,
    ) -> Result<u64, PadReject> {
        if self.seen.contains_key(ack_id) {
            return Err(PadReject::Duplicate);
        }
        let sent = self.sent.get_mut(note_id).ok_or(PadReject::UnknownNote)?;
        if !sent.to.contains(&ack.by) {
            return Err(PadReject::NotATarget);
        }
        if sent.acks.iter().any(|a| a.by == ack.by) {
            return Err(PadReject::Duplicate);
        }
        let by = ack.by.clone();
        sent.acks.push(ack);
        let writer = sent.agent.clone();
        self.seen.insert(ack_id.to_owned(), exp);
        let cursor = self.append(EventKind::Ack, note_id, Some(by), exp);
        self.last_is_about(writer);
        Ok(cursor)
    }

    /// The node's receipt for `id`, a note or an ack this Device sent. A refused ack puts its
    /// note back among the pending, so it wakes the agent again. `None` if `id` is unknown.
    pub fn receipt(&mut self, id: &str, stored: bool, reason: String, now_ms: u64) -> Option<u64> {
        let (note_id, about) = match self.acks_out.remove(id) {
            Some(note_id) => {
                let n = self.received.get_mut(&note_id)?;
                n.acked = n.acked && stored;
                let by = n.answered_by.clone();
                if !stored {
                    n.answered_by = None;
                }
                (note_id, by)
            }
            None => {
                let s = self.sent.get_mut(id)?;
                s.stored = Some(stored);
                (id.to_owned(), s.agent.clone())
            }
        };
        let exp = self
            .received
            .get(&note_id)
            .map(|n| n.exp)
            .or_else(|| self.sent.get(&note_id).map(|s| s.exp))
            .unwrap_or(now_ms);
        (!stored).then(|| {
            let cursor = self.append(EventKind::Refused, &note_id, Some(reason), exp);
            self.last_is_about(about);
            cursor
        })
    }

    pub(super) fn last_is_about(&mut self, agent: Option<String>) {
        if let Some(e) = self.events.last_mut() {
            e.about = agent;
        }
    }

    /// Forgets everything past its `exp`.
    pub fn prune(&mut self, now_ms: u64) -> bool {
        let before = (
            self.received.len(),
            self.sent.len(),
            self.seen.len(),
            self.events.len(),
        );
        self.received.retain(|_, n| n.exp > now_ms);
        self.sent.retain(|_, n| n.exp > now_ms);
        self.seen.retain(|_, exp| *exp > now_ms);
        self.events.retain(|e| e.exp > now_ms);
        before
            != (
                self.received.len(),
                self.sent.len(),
                self.seen.len(),
                self.events.len(),
            )
    }
}
