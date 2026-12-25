//! The members' own notes of who a project's owner is (28), one for each member and project.

use sw_crypto::Kid;
use sw_model::IdFp;
use sw_protocol::gate::Verified;
use sw_protocol::payload::Joined;

use super::members::joined_key;
use super::{Effect, NodeCore, NodeRefusal, PadRefusal};

impl NodeCore {
    pub(super) fn joined(
        &mut self,
        v: &Verified,
        j: &Joined,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let person = v.body.iss.clone();
        if self.owner_of_root(&j.project)? != j.owner {
            return Err(PadRefusal::NotTheOwner.into());
        }
        let members = self.tree.members(&j.project);
        if !members.is_some_and(|m| m.contains(&person)) {
            return Err(NodeRefusal::NotAMember);
        }
        self.pad_proof(v, &j.proof.0)?;
        let key = (j.project.clone(), person.clone());
        let replaced = self.joined.get(&key).map_or(0, |(_, bytes)| bytes.len());
        self.words_room(&person, bytes.len().saturating_sub(replaced))?;
        let rate = self.rules.limits.pad_rate_per_min;
        if !self.pad.rate.take(&person, now_ms, rate) {
            return Err(NodeRefusal::RateLimited);
        }
        self.joined.insert(key, (v.kid, bytes.to_vec()));
        let mut effects = self.send_to_online(&self.sessions_of(&person), bytes);
        effects.push(Effect::Put {
            key: joined_key(&j.project, &person),
            value: bytes.to_vec(),
        });
        Ok(effects)
    }

    /// Forgets whom the signed-out Device `kid` of `person` named as the owner of a project.
    pub(super) fn forget_joined_of(&mut self, person: &IdFp, kid: &Kid) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.joined.retain(|(project, by), (signer, _)| {
            let gone = by == person && signer == kid;
            if gone {
                effects.push(Effect::Delete {
                    key: joined_key(project, by),
                });
            }
            !gone
        });
        effects
    }
}
