//! A Person's Devices at the node: telling the others when one is added, and signing one out
//! (type 26). A signed-out key can never enrol again, and from then on the node relays that
//! Device nothing: every later note and board is sealed without it.

use std::collections::BTreeSet;

use sw_crypto::{Kid, kid_of};
use sw_model::space::own_space;
use sw_model::{Cid, IdFp};
use sw_protocol::gate::{Verified, verify_proof};
use sw_protocol::payload::SignOut;

use super::dispatch::person_key;
use super::pad::ledger::proof_key;
use super::signed_out::{Gone, key_of};
use super::{Effect, NodeCore, NodeRefusal, PadRefusal};
use crate::identity::CitadelIdentity;

impl NodeCore {
    pub(super) fn send_to_online(&self, to: &[Cid], bytes: &[u8]) -> Vec<Effect> {
        to.iter()
            .filter(|cid| self.online.contains(cid))
            .map(|cid| Effect::Send {
                to: *cid,
                bytes: bytes.to_vec(),
            })
            .collect()
    }

    /// The Person's private space and every project they are a member of.
    pub(super) fn projects_with(&self, person: &IdFp) -> Vec<String> {
        let mut out = vec![own_space(person)];
        out.extend(self.tree.projects_of(person));
        out
    }

    /// Sends the member directory of `projects` to every member Device that is online: who to
    /// seal to has just changed.
    pub(super) fn push_directories(&self, projects: &[String]) -> Result<Vec<Effect>, NodeRefusal> {
        let mut effects = Vec::new();
        // Without its owner's policy a project takes no note or board, so nobody seals for it.
        for project in projects.iter().filter(|p| self.pad_retention(p).is_ok()) {
            for person in self.pad_members(project).unwrap_or_default() {
                for cid in self.sessions_of(&person) {
                    effects.extend(self.pad_directory(cid, project)?);
                }
            }
        }
        Ok(effects)
    }

    /// The directories of a session that just opened: what changed while it was away.
    pub(super) fn directories_for(&self, cid: Cid) -> Vec<Effect> {
        let person = self.directory.endpoint(cid).map(|(p, _)| p);
        // Only a Device that proved its keys can be sealed to, or needs to know who can.
        let Some(person) = person.filter(|_| self.pad.proofs.of(cid).is_some()) else {
            return Vec::new();
        };
        self.projects_with(person)
            .iter()
            .filter_map(|p| self.pad_directory(cid, p).ok())
            .flatten()
            .collect()
    }

    pub(super) fn device_added(&self, person: &IdFp) -> Result<Vec<Effect>, NodeRefusal> {
        self.push_directories(&self.projects_with(person))
    }

    pub(super) fn sign_out(
        &mut self,
        v: &Verified,
        s: &SignOut,
        bytes: &[u8],
    ) -> Result<Vec<Effect>, NodeRefusal> {
        self.pad_proof(v, &s.proof.0)?;
        let target = verify_proof(&s.target.0, &self.rules.sign_in_issuer, &CitadelIdentity)
            .map_err(|_| PadRefusal::BadProof)?;
        let person = v.body.iss.clone();
        if target.id_fp != person || kid_of(&target.sign_pk) != s.kid {
            return Err(PadRefusal::BadProof.into());
        }
        // Asked again: it is done.
        if let Some(g) = self.tree.signed_out.0.get(&s.kid)
            && g.person == person
        {
            return Ok(self.sign_out_again(v, &s.kid, g.clone(), bytes));
        }
        let mut record = self
            .directory
            .person(&person)
            .ok_or(NodeRefusal::UnknownPerson)?
            .clone();
        // Every account the key was enrolled under, not the first one.
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut record.endpoints)
            .into_iter()
            .partition(|e| kid_of(&e.sign_pk) == s.kid);
        record.endpoints = kept;
        let gone: Vec<Cid> = gone.into_iter().map(|e| e.cid).collect();
        let cid = *gone.first().ok_or(NodeRefusal::NoSuchEndpoint)?;
        let mut effects = vec![
            Effect::Put {
                key: person_key(&person),
                value: sw_protocol::record::record_to_bytes(&record)?,
            },
            Effect::Put {
                key: key_of(&s.kid, cid, &person),
                value: bytes.to_vec(),
            },
        ];
        self.directory.put(record);
        for cid in &gone {
            effects.push(Effect::Delete {
                key: proof_key(*cid),
            });
            self.pad.proofs.drop_of(*cid);
            effects.extend(self.drop_boards_of(*cid));
        }
        // Everybody who seals to this Person checks the sign-out for themselves.
        let mut told: Vec<Cid> = gone;
        let peers = self.peers_of(&person);
        effects.extend(self.forget_joined_of(&person, &s.kid));
        for peer in peers {
            told.extend(self.sessions_of(&peer));
        }
        effects.extend(self.send_to_online(&told, bytes));
        self.tree.signed_out.0.insert(
            s.kid,
            Gone {
                cid,
                person: person.clone(),
                by: v.kid,
                bytes: bytes.to_vec(),
            },
        );
        effects.extend(self.push_directories(&self.projects_with(&person))?);
        Ok(effects)
    }

    /// The order `held` was given again. If the Device that gave it was signed out since, readers
    /// may refuse it, so the newer one takes its place.
    fn sign_out_again(&mut self, v: &Verified, kid: &Kid, held: Gone, bytes: &[u8]) -> Vec<Effect> {
        if !self.tree.signed_out.contains(&held.by) {
            return self.send_to_online(&[v.body.from], &held.bytes);
        }
        let peers = self.peers_of(&held.person);
        let told: Vec<Cid> = peers.iter().flat_map(|p| self.sessions_of(p)).collect();
        let mut effects = self.send_to_online(&told, bytes);
        effects.push(Effect::Put {
            key: key_of(kid, held.cid, &held.person),
            value: bytes.to_vec(),
        });
        let now = Gone {
            by: v.kid,
            bytes: bytes.to_vec(),
            ..held
        };
        self.tree.signed_out.0.insert(*kid, now);
        effects
    }

    /// The Person, and everybody in a project with them.
    pub(super) fn peers_of(&self, person: &IdFp) -> BTreeSet<IdFp> {
        let projects = self.projects_with(person).into_iter();
        projects
            .filter_map(|p| self.pad_members(&p))
            .flatten()
            .collect()
    }
}
