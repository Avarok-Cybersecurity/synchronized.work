//! The signed-out Devices as the node keeps them for good, and who is told of which.

use std::collections::{BTreeMap, BTreeSet};

use sw_crypto::Kid;
use sw_model::{Cid, IdFp};

use super::members::stored;
use super::pad::ledger::hex;
use super::{Effect, NodeCore};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Gone {
    pub(super) cid: Cid,
    pub(super) person: IdFp,
    /// The Device that ordered it.
    pub(super) by: Kid,
    /// The signed 26, which every Device of the Person verifies for itself.
    pub(super) bytes: Vec<u8>,
}

/// The signed-out Devices, by signing key.
#[derive(Debug, Default)]
pub struct SignedOut(pub(super) BTreeMap<Kid, Gone>);

impl SignedOut {
    pub fn contains(&self, kid: &Kid) -> bool {
        self.0.contains_key(kid)
    }

    pub(super) fn size(&self) -> usize {
        self.0.values().map(|g| g.bytes.len()).sum()
    }

    /// How many of `person`'s Devices were signed out.
    pub(super) fn count(&self, person: &IdFp) -> usize {
        self.0.values().filter(|g| g.person == *person).count()
    }

    /// The orders of `which`: what a Device ordered goes before its own sign-out, after which
    /// readers refuse it.
    fn in_order(&self, which: impl Fn(&Gone) -> bool) -> Vec<&Vec<u8>> {
        let mut by: BTreeMap<Kid, Vec<Kid>> = BTreeMap::new();
        for (kid, gone) in self.0.iter().filter(|(_, g)| which(g)) {
            by.entry(gone.by).or_default().push(*kid);
        }
        let mut out = Vec::new();
        let mut done = BTreeSet::new();
        // A Device waits, on the stack, until what it had ordered is out.
        let mut stack: Vec<(Kid, bool)> = by.values().flatten().map(|k| (*k, false)).collect();
        while let Some((kid, ordered)) = stack.pop() {
            if ordered {
                out.extend(self.0.get(&kid).map(|g| &g.bytes));
            } else if done.insert(kid) {
                stack.push((kid, true));
                stack.extend(by.get(&kid).into_iter().flatten().map(|k| (*k, false)));
            }
        }
        out
    }
}

pub(super) fn key_of(kid: &Kid, cid: Cid, person: &IdFp) -> String {
    format!("signedout/{}/{cid:020}/{person}", hex(kid))
}

impl NodeCore {
    /// What a session that just opened must know: that its own Device was signed out, or which
    /// of its Person's other Devices, and of the people it works with, were.
    pub(super) fn sign_outs_for(&self, cid: Cid) -> Vec<Effect> {
        let person = self.directory.endpoint(cid).map(|(p, _)| p);
        let peers = person.map(|p| self.peers_of(p)).unwrap_or_default();
        let to = |bytes: &Vec<u8>| Effect::Send {
            to: cid,
            bytes: bytes.clone(),
        };
        let theirs = |g: &Gone| g.cid == cid || peers.contains(&g.person);
        self.tree
            .signed_out
            .in_order(theirs)
            .into_iter()
            .map(to)
            .collect()
    }

    /// `person` just came into `project`: they hear which Devices of the people new to them
    /// were signed out, and those which of theirs, before anything those Devices had signed.
    pub(super) fn tell_sign_outs(&self, person: &IdFp, project: &str) -> Vec<Effect> {
        let mut new = self.pad_members(project).unwrap_or_default();
        for other in self.projects_with(person).iter().filter(|p| *p != project) {
            for known in self.pad_members(other).unwrap_or_default() {
                new.remove(&known);
            }
        }
        new.remove(person);
        let all = &self.tree.signed_out;
        let mut effects = Vec::new();
        for bytes in all.in_order(|g| new.contains(&g.person)) {
            effects.extend(self.send_to_online(&self.sessions_of(person), bytes));
        }
        let others: Vec<Cid> = new.iter().flat_map(|p| self.sessions_of(p)).collect();
        for bytes in all.in_order(|g| g.person == *person) {
            effects.extend(self.send_to_online(&others, bytes));
        }
        effects
    }

    /// Loads one sign-out; `Ok(false)` if `key` is not one.
    pub(crate) fn sign_out_load(&mut self, key: &str, value: &[u8]) -> Result<bool, String> {
        let Some(rest) = key.strip_prefix("signedout/") else {
            return Ok(false);
        };
        let mut parts = rest.split('/');
        let (Some(kid), Some(cid), Some(person), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err("bad sign-out key".into());
        };
        let kid = super::load::hex32(kid).ok_or("bad sign-out kid")?;
        let gone = Gone {
            cid: cid.parse().map_err(|_| "bad sign-out cid")?,
            person: IdFp::parse(person).map_err(|_| "bad sign-out person")?,
            by: stored(value)?.0,
            bytes: value.to_vec(),
        };
        self.tree.signed_out.0.insert(kid, gone);
        Ok(true)
    }
}
