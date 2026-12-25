//! How much the signed words on members (27, 28) may take of the node's storage. They are kept for
//! good, so what a list lets in is charged from the start for the lists that take it out again:
//! taking somebody out never depends on there being room.

use std::collections::BTreeSet;

use sw_model::IdFp;

use super::members::Lists;
use super::{NodeCore, NodeRefusal, PadRefusal, tree::Tree};

/// Held back for each person let into a project: a whole new list, by a Device that had none.
const TO_TAKE_OUT: usize = 24 * 1024;
/// Signed-out Devices of one Person. Past it nothing new enrols; signing out is never refused.
const SIGNED_OUT_MAX: usize = 128;
/// The same, once the total is full.
const SIGNED_OUT_FULL: usize = 16;

impl Tree {
    /// Whom the lists of `project` let in, whether or not they joined.
    pub(super) fn let_in(&self, project: &str) -> BTreeSet<IdFp> {
        let gone = |kid: &_| self.signed_out.contains(kid);
        let lists = self.lists.get(project);
        lists.map_or_else(BTreeSet::new, |l| l.decisions.members(&gone))
    }

    pub(super) fn charge(&self, project: &str) -> usize {
        let bytes = self.lists.get(project).map_or(0, Lists::size);
        bytes + self.let_in(project).len() * TO_TAKE_OUT
    }
}

impl NodeCore {
    /// Whether `person` may take `more` room for 27s and 28s. A share of their own: notes that
    /// fill the scratchpad's cannot keep an owner from letting somebody in.
    pub(super) fn words_room(&self, person: &IdFp, more: usize) -> Result<(), PadRefusal> {
        let owned = |project: &str| self.owner_of_root(project).is_ok_and(|o| o == *person);
        let lists = self.tree.lists.keys().filter(|project| owned(project));
        let lists: usize = lists.map(|project| self.tree.charge(project)).sum();
        let joined = self.joined.iter().filter(|((_, by), _)| by == person);
        let joined: usize = joined.map(|(_, (_, bytes))| bytes.len()).sum();
        let limits = self.rules.limits;
        let room = lists + joined + more <= limits.pad_bytes_per_person
            && self.words_size() + more <= limits.pad_bytes_total;
        room.then_some(()).ok_or(PadRefusal::StorageFull)
    }

    /// Everything about members and signed-out Devices that is kept for good.
    fn words_size(&self) -> usize {
        let lists: usize = self.tree.lists.keys().map(|p| self.tree.charge(p)).sum();
        let joined: usize = self.joined.values().map(|(_, bytes)| bytes.len()).sum();
        lists + joined + self.tree.signed_out.size()
    }

    /// Whether one more Device of `person`'s, which they may sign out one day, may enrol.
    pub(super) fn room_to_sign_out(&self, person: &IdFp) -> Result<(), NodeRefusal> {
        let full = self.words_size() > self.rules.limits.pad_bytes_total;
        let max = if full {
            SIGNED_OUT_FULL
        } else {
            SIGNED_OUT_MAX
        };
        (self.tree.signed_out.count(person) < max)
            .then_some(())
            .ok_or(NodeRefusal::CapReached("signed-out devices"))
    }
}
