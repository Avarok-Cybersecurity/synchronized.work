//! What still waits for whom. The app reads along and never acknowledges, so nothing waits
//! for a Device signed in for it.

use std::collections::BTreeSet;

use sw_model::{Cid, IdFp};

use super::ledger::{Acker, Entry};
use crate::core::NodeCore;

impl NodeCore {
    /// Whether one of `targets` already has as many waiting notes in `project` as it may.
    pub(super) fn pad_full(&self, project: &str, targets: &BTreeSet<IdFp>, now_ms: u64) -> bool {
        let max = self.rules.limits.pad_pending_max;
        self.pad.projects.get(project).is_some_and(|p| {
            targets.iter().any(|t| {
                let waiting = |e: &&Entry| {
                    e.exp > now_ms && e.devices.iter().any(|cid| self.pad_waits(e, t, *cid))
                };
                p.notes.values().filter(waiting).count() >= max
            })
        })
    }

    fn pad_waits(&self, e: &Entry, person: &IdFp, cid: Cid) -> bool {
        !self.pad.proofs.is_app(cid)
            && self
                .directory
                .endpoint(cid)
                .is_some_and(|(p, _)| p == person)
            && e.pending_for(person, cid)
    }

    /// Whether a Device that connects is sent the note: a machine until it is acknowledged,
    /// the app for as long as the note is kept.
    pub(super) fn pad_owed(&self, e: &Entry, person: &IdFp, cid: Cid) -> bool {
        if self.pad.proofs.is_app(cid) {
            return e.targets.contains(person) && e.devices.contains(&cid);
        }
        e.pending_for(person, cid)
    }

    /// Whether a Device that connects is sent `by`'s ack of the note: the writer gets every
    /// one but its own, a reader its Person's, the app each one in its own private space.
    pub(super) fn pad_ack_owed(&self, e: &Entry, by: &Acker, person: &IdFp, cid: Cid) -> bool {
        if e.from_cid == cid {
            return *by != e.acker(person, cid);
        }
        let own_app = self.pad.proofs.is_app(cid) && e.from_person == *person;
        e.devices.contains(&cid) && (*by == Acker::Person(person.clone()) || own_app)
    }
}
