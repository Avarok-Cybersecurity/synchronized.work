//! 19 `PAD_ACK` at the node: a target acknowledges a live note once; the ack is stored
//! beside the note and relayed to the note's sender Device, now or when it next connects.

use sw_model::Cid;
use sw_protocol::gate::Verified;
use sw_protocol::payload::PadAck;

use super::PadRefusal;
use super::ledger::ack_key;
use crate::core::{Effect, NodeCore, NodeRefusal};

impl NodeCore {
    pub(in crate::core) fn pad_ack(
        &mut self,
        v: &Verified,
        a: &PadAck,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        self.pad_proof(v, &a.proof.0)?;
        let by = v.body.iss.clone();
        let entry = self
            .pad
            .projects
            .get(&a.project)
            .and_then(|p| p.notes.get(&a.note_id))
            .filter(|e| e.exp > now_ms)
            .ok_or(PadRefusal::NoSuchNote)?;
        if !entry.targets.contains(&by) {
            return Err(PadRefusal::NotATarget.into());
        }
        // A note to one's own Devices is acknowledged by each machine it was sealed to, and by
        // its writer's when it is for an agent there.
        let own = by == entry.from_person;
        let owes = entry.acker(&by, v.body.from);
        let written_here = entry.from_cid == v.body.from;
        if own && !written_here && !entry.devices.contains(&v.body.from) {
            return Err(PadRefusal::NotATarget.into());
        }
        if entry.acks.contains_key(&owes) {
            return Err(PadRefusal::AlreadyAcked.into());
        }
        let (sender, author) = (entry.from_cid, entry.from_person.clone());
        // A reply is for the sender; the acker's own app may read along with their machines.
        let mine_reads_along = |cid| {
            own && self.pad.proofs.is_app(cid)
                && self.directory.endpoint(cid).is_some_and(|(p, _)| *p == by)
        };
        let to_sender = a.reply.as_ref().is_none_or(|r| {
            let mut keys = r.keys.iter().map(|k| k.cid);
            keys.clone().all(|k| k == sender || mine_reads_along(k))
                && (written_here || keys.any(|k| k == sender))
        });
        // A sender signed out since then is told nothing more, and is no one to reply to.
        let there = self
            .directory
            .endpoint(sender)
            .is_some_and(|(p, _)| *p == entry.from_person);
        if !to_sender || (a.reply.is_some() && !there) {
            return Err(PadRefusal::BadRecipients.into());
        }
        // The acker's Devices that hold the note: all of them once it is dealt with for their
        // Person, only the app when each machine answers for itself.
        let holds = |cid: &&Cid| {
            **cid != v.body.from
                && **cid != sender
                && self
                    .directory
                    .endpoint(**cid)
                    .is_some_and(|(p, _)| *p == by)
                && (!own || self.pad.proofs.is_app(**cid))
        };
        let mut informed: Vec<Cid> = entry.devices.iter().filter(holds).copied().collect();
        informed.extend((there && !written_here).then_some(sender));
        // It is kept with the note, and counts against the note's author like the note does.
        self.pad_room(&author, bytes.len(), now_ms)?;
        let rate = self.rules.limits.pad_rate_per_min;
        if !self.pad.answers.take(&by, now_ms, rate) {
            return Err(PadRefusal::RateLimited.into());
        }
        let mut effects = vec![Effect::Put {
            key: ack_key(&a.project, &a.note_id, &owes),
            value: bytes.to_vec(),
        }];
        effects.extend(self.send_to_online(&informed, bytes));
        if let Some(e) = self
            .pad
            .projects
            .get_mut(&a.project)
            .and_then(|p| p.notes.get_mut(&a.note_id))
        {
            e.acks.insert(owes, bytes.to_vec());
        }
        effects.push(Self::pad_receipt(v.body.from, &a.project, v, None)?);
        Ok(effects)
    }
}
