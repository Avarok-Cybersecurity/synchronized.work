//! Who belongs to a project, in the words of its owner (27, 28). The node keeps the member list,
//! but what is written for a project is sealed to its members' Devices, so a reader takes a
//! member only on the owner's signature, never on the node's word.

use std::collections::{BTreeMap, BTreeSet};

use sw_model::IdFp;
use sw_model::membership::{Stand, Statement};

use crate::WireError;
use crate::wire::{Bytes, wire_text};

/// People one Device's statement names, those it took out included.
pub const MEMBERS_MAX: usize = 512;
/// Of those, whom it may add by letting them in: the rest is for removals.
pub const LET_IN_MAX: usize = MEMBERS_MAX / 2;
/// Removals one statement names as read, all people together.
const READ_MAX: usize = 1024;
/// The Devices of one owner whose statements are kept for a project.
pub const SIGNERS_MAX: usize = 64;

wire_text! {
    /// A removal the signer of [`Members`] had read: `kid`'s `out_at` for that person.
    pub struct ReadRemoval {
        kid: [u8; 32],
        out_at: u64,
    }
}

wire_text! {
    /// One person in [`Members`]: a `sw_model::membership::Stand`.
    pub struct MemberStand {
        person: IdFp,
        is_in: bool,
        read: Vec<ReadRemoval>,
        out_at: u64,
    }
}

wire_text! {
    /// 27 `MEMBERS`, signed by a Device of the project's owner: whom it let into the project or
    /// took out of it, and what it had read (`sw_model::membership`).
    pub struct Members {
        project: String,
        seq: u64,
        people: Vec<MemberStand>,
        proof: Bytes,
    }
    check = Members::check;
}

impl Members {
    pub fn new(
        project: String,
        s: &Statement<[u8; 32], IdFp>,
        proof: Vec<u8>,
    ) -> Result<Self, WireError> {
        let read = |r: &BTreeMap<[u8; 32], u64>| {
            r.iter()
                .map(|(kid, out_at)| ReadRemoval {
                    kid: *kid,
                    out_at: *out_at,
                })
                .collect()
        };
        let people = s.people.iter().map(|(person, s)| MemberStand {
            person: person.clone(),
            is_in: s.read.is_some(),
            read: s.read.as_ref().map(read).unwrap_or_default(),
            out_at: s.out_at,
        });
        let list = Self {
            project,
            seq: s.seq,
            people: people.collect(),
            proof: Bytes(proof),
        };
        list.check().map(|()| list)
    }

    pub fn statement(&self) -> Statement<[u8; 32], IdFp> {
        let stand = |p: &MemberStand| Stand {
            read: p
                .is_in
                .then(|| p.read.iter().map(|r| (r.kid, r.out_at)).collect()),
            out_at: p.out_at,
        };
        let people = self.people.iter();
        Statement {
            seq: self.seq,
            people: people.map(|p| (p.person.clone(), stand(p))).collect(),
        }
    }

    fn check(&self) -> Result<(), WireError> {
        // Nobody is named twice or for nothing, no removal is newer than the statement itself, and only who
        // is let in has removals read for them.
        let named: BTreeSet<&IdFp> = self.people.iter().map(|p| &p.person).collect();
        let read: usize = self.people.iter().map(|p| p.read.len()).sum();
        if self.seq > 0
            && named.len() == self.people.len()
            && self.people.len() <= MEMBERS_MAX
            && read <= READ_MAX
            && self
                .people
                .iter()
                .all(|p| p.out_at <= self.seq && (p.is_in || p.out_at > 0 && p.read.is_empty()))
        {
            Ok(())
        } else {
            Err(WireError::Length("MEMBERS limit"))
        }
    }
}

wire_text! {
    /// 28 `JOINED`, signed by a Device of a member for that Person's other Devices: whom the
    /// invite, which came from the owner and not from the node, named as the owner.
    pub struct Joined {
        project: String,
        owner: IdFp,
        proof: Bytes,
    }
}
