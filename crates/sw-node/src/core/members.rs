//! What an owner's Devices signed about who is in a project (27), and the members' own notes of
//! who the owner is (28). The node keeps and applies both, but it cannot write either: every
//! reader checks the signatures itself.

use std::collections::{BTreeMap, BTreeSet};

use sw_crypto::Kid;
use sw_model::membership::{Decisions, Statement};
use sw_model::{Cid, IdFp};
use sw_protocol::body::Body;
use sw_protocol::gate::Verified;
use sw_protocol::payload::members::SIGNERS_MAX;
use sw_protocol::payload::{Members, Payload};
use sw_protocol::signed::SwMessage;

use super::load::hex32;
use super::pad::ledger::{hex, project_of};
use super::tree::Tree;
use super::{Effect, NodeCore, NodeRefusal, PadRefusal};

/// One project's statements, by the Device that signed each. Those of Devices signed out since
/// stay: their removals still count, for every reader.
#[derive(Debug, Clone, Default)]
pub struct Lists {
    pub(super) decisions: Decisions<Kid, IdFp>,
    pub(super) bytes: BTreeMap<Kid, Vec<u8>>,
}

/// The members' 28s, by project and member: who signed it, and the message.
pub type JoinedNotes = BTreeMap<(String, IdFp), (Kid, Vec<u8>)>;

fn list_key(project: &str, by: &Kid) -> String {
    format!("members/{}/{}", hex(project.as_bytes()), hex(by))
}

pub(super) fn joined_key(project: &str, person: &IdFp) -> String {
    format!("joined/{}/{person}", hex(project.as_bytes()))
}

impl Lists {
    pub(super) fn size(&self) -> usize {
        self.bytes.values().map(Vec::len).sum()
    }
}

impl Tree {
    /// A project's members: its owner and every co-worker admitted to one of its Tasks
    /// (admission is the owner's decision), once there is a list only those it lets in. `None`
    /// if `project` is not a root Task.
    pub fn members(&self, project: &str) -> Option<BTreeSet<IdFp>> {
        let root = self.tasks.get(project)?;
        if root.parent.is_some() {
            return None;
        }
        let mut out = BTreeSet::from([self.project_owner(root)]);
        let lists = self.lists.get(project);
        let gone = |kid: &Kid| self.signed_out.contains(kid);
        for task in self.tasks.values().filter(|t| t.project == project) {
            let admitted = task.coworkers().into_iter();
            out.extend(admitted.filter(|p| lists.is_none_or(|l| l.decisions.is_in(p, &gone))));
        }
        Some(out)
    }

    /// The projects `person` is a member of.
    pub(super) fn projects_of(&self, person: &IdFp) -> Vec<String> {
        self.tasks
            .values()
            .filter(|t| t.parent.is_none())
            .filter(|t| self.members(&t.id).is_some_and(|m| m.contains(person)))
            .map(|t| t.id.clone())
            .collect()
    }
}

impl NodeCore {
    /// Takes a list in; returns what the project had before.
    fn put_list(
        &mut self,
        project: &str,
        by: Kid,
        next: Statement<Kid, IdFp>,
        bytes: Vec<u8>,
    ) -> Option<Lists> {
        let before = self.tree.lists.get(project).cloned();
        let held = self.tree.lists.entry(project.to_owned()).or_default();
        held.decisions.take(by, next);
        held.bytes.insert(by, bytes);
        before
    }

    /// The owner of `project`, a root Task.
    pub(super) fn owner_of_root(&self, project: &str) -> Result<IdFp, NodeRefusal> {
        let root = self.tree.get(project).ok_or(NodeRefusal::NoSuchTask)?;
        if root.parent.is_some() {
            return Err(NodeRefusal::NotAProject);
        }
        Ok(self.tree.project_owner(root))
    }

    pub(super) fn member_list(
        &mut self,
        v: &Verified,
        m: &Members,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        if self.owner_of_root(&m.project)? != v.body.iss {
            return Err(PadRefusal::NotTheOwner.into());
        }
        self.pad_proof(v, &m.proof.0)?;
        let next = m.statement();
        let held = self.tree.lists.get(&m.project);
        let signers = held.map_or(0, |l| l.bytes.len());
        if let Some(lists) = held
            && let Some(bytes) = lists.bytes.get(&v.kid)
        {
            if lists.decisions.by.get(&v.kid) == Some(&next) {
                // Sent again: only its sender does not know that it arrived.
                return Ok(self.send_to_online(&[v.body.from], bytes));
            }
            if !lists.decisions.follows(&v.kid, &next) {
                return Err(NodeRefusal::StaleVersion);
            }
        } else if signers >= SIGNERS_MAX {
            return Err(NodeRefusal::CapReached("member lists of a project"));
        }
        let before = self.tree.members(&m.project).unwrap_or_default();
        let (charged, was) = (self.tree.charge(&m.project), self.tree.let_in(&m.project));
        let replaced = self.put_list(&m.project, v.kid, next, bytes.to_vec());
        let more = self.tree.charge(&m.project).saturating_sub(charged);
        let is = self.tree.let_in(&m.project);
        // Only taking out: as often as somebody was let in, whatever else this Person writes.
        let only_out = is.is_subset(&was) && is != was;
        let rate = self.rules.limits.pad_rate_per_min;
        let room = if more == 0 {
            Ok(())
        } else {
            // This list is in the sum already.
            self.words_room(&v.body.iss, 0)
        };
        let refused = match room {
            Err(full) => Some(full.into()),
            Ok(()) if only_out || self.pad.rate.take(&v.body.iss, now_ms, rate) => None,
            Ok(()) => Some(NodeRefusal::RateLimited),
        };
        if let Some(refused) = refused {
            match replaced {
                Some(lists) => self.tree.lists.insert(m.project.clone(), lists),
                None => self.tree.lists.remove(&m.project),
            };
            return Err(refused);
        }
        let after = self.tree.members(&m.project).unwrap_or_default();
        let mut effects: Vec<Effect> = after
            .difference(&before)
            .flat_map(|p| self.tell_sign_outs(p, &m.project))
            .collect();
        // The message alone: whoever it changes something for asks for the directory.
        let told = before.union(&after);
        let sessions: Vec<Cid> = told.flat_map(|p| self.sessions_of(p)).collect();
        effects.extend(self.send_to_online(&sessions, bytes));
        effects.push(Effect::Put {
            key: list_key(&m.project, &v.kid),
            value: bytes.to_vec(),
        });
        Ok(effects)
    }

    /// What `person`'s Device `to` checks a directory of `project` against, sent before it.
    pub(super) fn membership_for(&self, to: Cid, person: &IdFp, project: &str) -> Vec<Effect> {
        let joined = self.joined.get(&(project.to_owned(), person.clone()));
        let lists = self.tree.lists.get(project);
        let lists = lists.into_iter().flat_map(|l| l.bytes.values());
        joined
            .map(|(_, bytes)| bytes)
            .into_iter()
            .chain(lists)
            .map(|bytes| Effect::Send {
                to,
                bytes: bytes.clone(),
            })
            .collect()
    }

    /// Loads one list or one 28; `Ok(false)` if `key` is neither.
    pub(crate) fn members_load(&mut self, key: &str, value: &[u8]) -> Result<bool, String> {
        if let Some(rest) = key.strip_prefix("members/") {
            let (project, by) = rest.split_once('/').ok_or("bad member list key")?;
            let by = hex32(by).ok_or("bad member list signer")?;
            let Payload::Members(m) = stored(value)?.1 else {
                return Err("a stored member list is a 27".into());
            };
            let lists = self.tree.lists.entry(project_of(project)?).or_default();
            lists.decisions.take(by, m.statement());
            lists.bytes.insert(by, value.to_vec());
        } else if let Some(rest) = key.strip_prefix("joined/") {
            let (project, person) = rest.split_once('/').ok_or("bad joined key")?;
            let person = IdFp::parse(person).map_err(|_| "bad joined person")?;
            let note = (stored(value)?.0, value.to_vec());
            self.joined.insert((project_of(project)?, person), note);
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}

/// Who signed a stored message, and what it says.
pub(super) fn stored(value: &[u8]) -> Result<(Kid, Payload), String> {
    match SwMessage::from_bytes(value).map_err(|e| format!("{e:?}"))? {
        SwMessage::Signed { signed, .. } => {
            let body = Body::from_bytes(&signed.body.0).map_err(|e| format!("{e:?}"))?;
            Ok((signed.kid, body.payload))
        }
        SwMessage::Unsigned(_) => Err("not signed".into()),
    }
}
