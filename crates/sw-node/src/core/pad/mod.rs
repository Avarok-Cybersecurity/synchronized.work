//! The developer scratchpad's rules at the node (types 18–22). The node checks who may write
//! to whom and how often, stores the signed bytes and relays them; it never opens a body
//! (each is sealed to the recipients' Devices) and readers verify every note themselves.

mod ack;
mod deliver;
pub mod ledger;
mod load;

use std::collections::BTreeSet;

use sw_model::space::owner_of;
use sw_model::{Cid, EndpointKind, IdFp};
use sw_protocol::gate::{Verified, verify_proof};
use sw_protocol::payload::pad::{STORAGE_FULL, pad_limits};
use sw_protocol::payload::{PadNote, PadPolicy, PadReceipt, PadScope, Payload};
use sw_protocol::signed::SwMessage;

use super::{Effect, NodeCore, NodeRefusal};
use crate::identity::CitadelIdentity;
use ledger::{Entry, note_key, policy_key, policy_value};

/// Why the scratchpad refused a write; the sender gets it in a `PAD_RECEIPT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadRefusal {
    NoSuchProject,
    /// The project owner has not set `PAD_POLICY` (no retention is assumed).
    NoPolicy,
    /// `exp - iat` exceeds the project's retention.
    TooLong,
    /// The carried proof is not the signing Device's.
    BadProof,
    NotAMember,
    NoTargets,
    /// A sealed key for a CID that is not a target's Device, or a target with none.
    BadRecipients,
    RateLimited,
    PendingFull,
    /// The sender's stored notes and boards are at `SW_PAD_BYTES_PER_PERSON`.
    StorageFull,
    NoSuchNote,
    NotATarget,
    AlreadyAcked,
    NotTheOwner,
}

impl PadRefusal {
    pub fn reason(self) -> String {
        match self {
            Self::StorageFull => STORAGE_FULL.to_owned(),
            r => format!("{r:?}"),
        }
    }
}

impl From<PadRefusal> for NodeRefusal {
    fn from(r: PadRefusal) -> Self {
        Self::Pad(r)
    }
}

impl NodeCore {
    /// The members of a private space (its Person) or of a project ([`super::tree::Tree::members`]); `None` if no such project.
    pub fn pad_members(&self, project: &str) -> Option<BTreeSet<IdFp>> {
        if let Some(person) = owner_of(project) {
            let known = self.directory.person(&person).is_some();
            return known.then(|| BTreeSet::from([person]));
        }
        self.tree.members(project)
    }

    pub(super) fn pad_receipt(
        to: Cid,
        project: &str,
        v: &Verified,
        refused: Option<PadRefusal>,
    ) -> Result<Effect, NodeRefusal> {
        let receipt = PadReceipt {
            project: project.to_owned(),
            id: v.signal_id,
            typ: v.body.payload.typ(),
            stored: refused.is_none(),
            reason: refused.map(PadRefusal::reason),
        };
        let bytes = SwMessage::Unsigned(Payload::PadReceipt(receipt)).to_bytes()?;
        Ok(Effect::Send { to, bytes })
    }

    /// The carried proof must be the very Device that signed.
    pub(super) fn pad_proof(&self, v: &Verified, proof: &[u8]) -> Result<(), PadRefusal> {
        let issuer = &self.rules.sign_in_issuer;
        let bound =
            verify_proof(proof, issuer, &CitadelIdentity).map_err(|_| PadRefusal::BadProof)?;
        let same = sw_crypto::kid_of(&bound.sign_pk) == v.kid
            && bound.cid == v.body.from
            && bound.id_fp == v.body.iss;
        same.then_some(()).ok_or(PadRefusal::BadProof)
    }

    /// The owner's policy; a private space has nobody to set one and keeps notes for as long
    /// as the protocol allows.
    pub(super) fn pad_retention(&self, project: &str) -> Result<u64, PadRefusal> {
        if owner_of(project).is_some() {
            return Ok(pad_limits::LIFETIME_MS);
        }
        self.pad
            .projects
            .get(project)
            .and_then(|p| p.retention_ms)
            .ok_or(PadRefusal::NoPolicy)
    }

    pub(super) fn pad_policy(
        &mut self,
        v: &Verified,
        p: &PadPolicy,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let root = self.tree.get(&p.project).ok_or(PadRefusal::NoSuchProject)?;
        if root.parent.is_some() {
            return Err(PadRefusal::NoSuchProject.into());
        }
        if self.tree.project_owner(root) != v.body.iss {
            return Err(PadRefusal::NotTheOwner.into());
        }
        self.pad
            .projects
            .entry(p.project.clone())
            .or_default()
            .retention_ms = Some(p.retention_ms);
        Ok(vec![Effect::Put {
            key: policy_key(&p.project),
            value: policy_value(p.retention_ms),
        }])
    }

    /// Whom a note is for. In a private space `All` is the sender's own other Devices; in a
    /// project it is everybody else, and one's own Devices are written to in the private space.
    fn pad_targets(&self, v: &Verified, n: &PadNote) -> Result<BTreeSet<IdFp>, PadRefusal> {
        let iss = &v.body.iss;
        let own = owner_of(&n.project).is_some();
        let members = self
            .pad_members(&n.project)
            .ok_or(PadRefusal::NoSuchProject)?;
        if !members.contains(iss) {
            return Err(PadRefusal::NotAMember);
        }
        let targets: BTreeSet<IdFp> = match n.scope {
            PadScope::All if own => members.clone(),
            PadScope::All => members.iter().filter(|m| *m != iss).cloned().collect(),
            PadScope::Members => n.to.iter().cloned().collect(),
        };
        if targets.is_empty() || targets.contains(iss) != own {
            return Err(PadRefusal::NoTargets);
        }
        if !targets.is_subset(&members) {
            return Err(PadRefusal::NotAMember);
        }
        let mut covered = BTreeSet::new();
        for key in &n.body.keys {
            match self.directory.endpoint(key.cid) {
                Some((p, EndpointKind::Device))
                    if targets.contains(p) && key.cid != v.body.from =>
                {
                    covered.insert(p.clone())
                }
                _ => return Err(PadRefusal::BadRecipients),
            };
        }
        if covered != targets {
            return Err(PadRefusal::BadRecipients);
        }
        Ok(targets)
    }

    /// Whether `more` bytes from `person` still fit what one Person, and all of them together,
    /// may have stored.
    pub(super) fn pad_room(
        &self,
        person: &IdFp,
        more: usize,
        now_ms: u64,
    ) -> Result<(), PadRefusal> {
        let notes = || self.pad.projects.values().flat_map(|p| p.notes.values());
        let live = notes().filter(|e| e.from_person == *person && e.exp > now_ms);
        let theirs = live.map(Entry::size).sum::<usize>()
            + self.board_bytes(&self.directory.endpoints_of(person));
        let all: usize = notes().map(Entry::size).sum();
        let limits = self.rules.limits;
        (theirs + more <= limits.pad_bytes_per_person && all + more <= limits.pad_bytes_total)
            .then_some(())
            .ok_or(PadRefusal::StorageFull)
    }

    pub(super) fn pad_note(
        &mut self,
        v: &Verified,
        n: &PadNote,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let retention = self.pad_retention(&n.project)?;
        if v.body.exp.saturating_sub(v.body.iat) > retention {
            return Err(PadRefusal::TooLong.into());
        }
        self.pad_proof(v, &n.proof.0)?;
        let targets = self.pad_targets(v, n)?;
        let max = self.rules.limits.pad_pending_max;
        let full = self.pad.projects.get(&n.project).is_some_and(|project| {
            targets.iter().any(|t| {
                let live = |e: &&Entry| {
                    e.exp > now_ms
                        && e.devices.iter().any(|cid| {
                            self.directory.endpoint(*cid).is_some_and(|(p, _)| p == t)
                                && e.pending_for(t, *cid)
                        })
                };
                project.notes.values().filter(live).count() >= max
            })
        });
        if full {
            return Err(PadRefusal::PendingFull.into());
        }
        self.pad_room(&v.body.iss, bytes.len(), now_ms)?;
        let rate = self.rules.limits.pad_rate_per_min;
        if !self.pad.rate.take(&v.body.iss, now_ms, rate) {
            return Err(PadRefusal::RateLimited.into());
        }
        let mut effects = self.pad_prune(&n.project, now_ms);
        let entry = Entry::new(bytes.to_vec(), targets, now_ms)?;
        effects.push(Effect::Put {
            key: note_key(&n.project, &v.signal_id),
            value: entry.encode()?,
        });
        for cid in entry.devices.iter().filter(|c| self.online.contains(c)) {
            effects.push(Effect::Send {
                to: *cid,
                bytes: bytes.to_vec(),
            });
        }
        self.pad
            .projects
            .entry(n.project.clone())
            .or_default()
            .notes
            .insert(v.signal_id, entry);
        effects.push(Self::pad_receipt(v.body.from, &n.project, v, None)?);
        Ok(effects)
    }
}
