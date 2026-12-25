//! What this Device decided and the node has not confirmed yet, sent until it has.

use sw_protocol::payload::Payload;

use super::{Daemon, now_ms};
use crate::projects::Known;

/// What the node has not confirmed is sent again after this long.
const REPEAT_MS: u64 = 60_000;

impl Daemon {
    /// What this Device decided and the node has not confirmed: its member lists and sign-outs.
    pub(super) fn decided(&self) -> Vec<Payload> {
        let due = self.projects.projects.iter().filter(|(_, k)| k.list_due);
        // Whom a leaving machine had let in is let in here first, so that nobody is out in
        // between; whom a thief keeps in can be taken out only after their machine is.
        let (first, last): (Vec<_>, Vec<_>) = due.partition(|(_, k)| !k.new_in.is_empty());
        let list = |(project, k): (&String, &Known)| self.list_payload(project, &k.decisions).ok();
        let due = self.pad.sign_outs_due.iter();
        let sign_outs = due.filter_map(|kid| self.sign_out_payload(kid).ok());
        let first = first.into_iter().filter_map(list).chain(sign_outs);
        first.chain(last.into_iter().filter_map(list)).collect()
    }

    /// Sends all of that now, if there is a session; a new session sends it anyway.
    pub(super) fn send_decided(&mut self) {
        if !self.online {
            return;
        }
        self.membership.decided_ms = now_ms();
        for payload in self.decided() {
            match self.signed(payload) {
                Ok((bytes, _)) => self.send(bytes),
                Err(e) => log::error!("sending a decision to the node: {e}"),
            }
        }
    }

    /// The node has no room for this Device's list of `project`. Whom it newly let in are taken
    /// back, so that it can still take somebody out: each of its lists says all it decided.
    pub(super) fn no_room(&mut self, project: &str) {
        let (kid, before) = (self.own_kid(), self.trusted(project));
        let known = self.projects.projects.get_mut(project);
        let Some(known) = known.filter(|k| k.list_due && !k.new_in.is_empty()) else {
            return;
        };
        let back: Vec<String> = known.new_in.iter().cloned().collect();
        let mut text = format!(
            "the node has no room for more members, so this device took back letting in: {}",
            back.join(", ")
        );
        if known.at_node || known.decisions.by.len() > 1 {
            known
                .decisions
                .withdraw(&kid, &std::mem::take(&mut known.new_in), now_ms());
        } else {
            // The first list says who is in. Cut short it would put the others out.
            known.decisions.by.clear();
            known.signed_at.clear();
            known.new_in.clear();
            known.list_due = false;
            // Asked for while those were trusted, it lacks them.
            self.membership.unconfirmed.remove(project);
            text += ", and nothing else it said of this project's members holds";
        }
        self.tell_change(project, &text);
        self.trust_changed(project, &before);
        self.save_projects();
        self.send_decided();
    }

    /// The node limits how much may be written at once: what it did not take is sent again.
    pub(super) fn repeat_decided(&mut self, now: u64) {
        if now.saturating_sub(self.membership.decided_ms) >= REPEAT_MS {
            self.send_decided();
        }
    }
}
