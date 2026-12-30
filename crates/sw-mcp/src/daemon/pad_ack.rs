//! Acknowledging a note, in the name of the agent that does it. Between one's own machines the
//! app gets a copy of the reply. A node from before the app takes a reply for the note's writer
//! only; it is then sent once more without the copies.

use data_encoding::BASE64URL_NOPAD;
use serde_json::{Value, json};
use sw_protocol::agent::AgentName;
use sw_protocol::body::Audience;
use sw_protocol::gate::BoundDevice;
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::{PadAck, PadSealed, PadText, Payload};
use sw_protocol::wire::Bytes;

use super::pad::hex32;
use super::{Daemon, now_ms};
use crate::pad::state::{DeviceKind, Received};

/// What the node says to a reply sealed to a Device it does not take one for.
const BAD_RECIPIENTS: &str = "BadRecipients";

/// A reply, if there is one, and the agent that gives it, if it has a name.
#[derive(Debug, Clone, Default)]
pub(crate) struct Answer {
    reply: Option<String>,
    by: Option<AgentName>,
}

impl Daemon {
    pub(super) fn pad_ack(
        &mut self,
        note_id: &str,
        reply: Option<String>,
        by: Option<AgentName>,
    ) -> Result<Value, String> {
        let apps = self.own_apps();
        let answer = Answer { reply, by };
        let note = self.unanswered(note_id, answer.by.as_ref())?;
        if note.from.device_kind != Some(DeviceKind::ThisMachine) {
            return self.ack_with_copies(note_id, answer, &apps);
        }
        let Answer { reply, by } = answer.clone();
        let at_node = self.answer_here(note_id, reply, by.as_ref())?;
        self.answered(note_id, &answer);
        if at_node && !apps.is_empty() {
            match self.signed_ack(&note, note_id, &answer, &apps) {
                Ok((_, bytes)) => self.send(bytes),
                Err(e) => log::warn!("scratchpad: the app gets no copy of an answer: {e}"),
            }
        }
        self.save_pad();
        self.wake_pad();
        Ok(json!({ "acked": note_id }))
    }

    /// The note, if `by` may still acknowledge it.
    fn unanswered(&self, note_id: &str, by: Option<&AgentName>) -> Result<Received, String> {
        hex32(note_id)?;
        let note = self.pad.received.get(note_id).ok_or("no such note here")?;
        if note.acked {
            let who = note.answered_by.as_ref();
            let who = who.map(|a| format!(" by {a}")).unwrap_or_default();
            return Err(format!("already acknowledged{who}"));
        }
        if by.is_some() && !note.is_for(by.map(AgentName::as_str)) {
            return Err(format!(
                "that note is for {} on this device, not for you; it stays there for them",
                note.for_agents.join(" and ")
            ));
        }
        Ok(note.clone())
    }

    fn answered(&mut self, note_id: &str, answer: &Answer) {
        if let Some(n) = self.pad.received.get_mut(note_id) {
            n.acked = true;
            n.answered_by = answer.by.as_ref().map(ToString::to_string);
        }
    }

    fn ack_with_copies(
        &mut self,
        note_id: &str,
        answer: Answer,
        copies: &[BoundDevice],
    ) -> Result<Value, String> {
        let note = self.unanswered(note_id, answer.by.as_ref())?;
        let own = note.project == self.own_project();
        let writer = note.from.device_cid;
        let copies: Vec<BoundDevice> = copies
            .iter()
            .filter(|a| own && a.cid != writer)
            .cloned()
            .collect();
        let (ack_id, bytes) = self.signed_ack(&note, note_id, &answer, &copies)?;
        self.answered(note_id, &answer);
        self.pad.acks_out.insert(ack_id.clone(), note_id.to_owned());
        if !copies.is_empty() {
            self.copied_replies.insert(ack_id.clone(), answer);
        }
        self.save_pad();
        self.send(bytes);
        Ok(json!({ "acked": note_id, "ack_id": ack_id }))
    }

    /// The acknowledgement and its id. Who gives it is said inside the sealed reply, so one
    /// with a name has a reply, which may be empty.
    pub(super) fn signed_ack(
        &mut self,
        note: &Received,
        note_id: &str,
        answer: &Answer,
        copies: &[BoundDevice],
    ) -> Result<(String, Vec<u8>), String> {
        let id = hex32(note_id)?;
        let sealed = match (&answer.reply, &answer.by) {
            (Some(_), _) => Some(self.seal_reply(note, &id, answer, copies)?),
            (None, Some(_)) => self.seal_reply(note, &id, answer, copies).ok(),
            (None, None) => None,
        };
        let payload = Payload::PadAck(PadAck {
            project: note.project.clone(),
            note_id: id,
            reply: sealed,
            proof: Bytes(self.own_proof()?),
        });
        let outbound = self
            .outbound
            .as_mut()
            .ok_or("not connected to the node yet")?;
        let bytes = outbound
            .sign_until(
                &self.keys.sign,
                Audience::Node,
                payload,
                now_ms(),
                note.exp,
                &mut self.entropy,
            )
            .map_err(|e| format!("{e:?}"))?;
        Ok((super::pad_in::signal_hex(&bytes)?, bytes))
    }

    fn seal_reply(
        &mut self,
        note: &Received,
        id: &[u8; 32],
        answer: &Answer,
        copies: &[BoundDevice],
    ) -> Result<PadSealed, String> {
        let mut to: Vec<Recipient<'_>> = copies
            .iter()
            .map(|a| Recipient {
                cid: a.cid,
                seal_pk: &a.seal_pk,
            })
            .collect();
        let seal_pk = BASE64URL_NOPAD
            .decode(note.from.seal_pk.as_bytes())
            .map_err(|e| e.to_string())?;
        if note.from.device_kind != Some(DeviceKind::ThisMachine) {
            // The writer may have been signed out or removed since: ask who is there now.
            let there = self.roster.get(&note.project).is_some_and(|all| {
                all.iter()
                    .any(|d| d.cid == note.from.device_cid && d.seal_pk == seal_pk)
            });
            if !there {
                return Err("the device that wrote this is not a confirmed member here (now); acknowledge it without a reply".into());
            }
            to.insert(
                0,
                Recipient {
                    cid: note.from.device_cid,
                    seal_pk: &seal_pk,
                },
            );
        }
        let text = PadText {
            body: answer.reply.clone().unwrap_or_default(),
            refs: Vec::new(),
        };
        let text = self.naming(&text, answer.by.as_ref(), &[]);
        let text = self.bound(text, &note.project, Some(id))?;
        seal_text(&text, &to, &mut self.entropy).map_err(|e| format!("{e:?}"))
    }

    /// The node's answer to an ack that carried copies: `true` if it refused them and the ack
    /// is on its way again without.
    pub(super) fn sent_without_copies(&mut self, ack_id: &str, stored: bool, reason: &str) -> bool {
        let Some(answer) = self.copied_replies.remove(ack_id) else {
            return false;
        };
        if stored || reason != BAD_RECIPIENTS {
            return false;
        }
        let Some(note_id) = self.pad.acks_out.remove(ack_id) else {
            return false;
        };
        if let Some(n) = self.pad.received.get_mut(&note_id) {
            n.acked = false;
        }
        match self.ack_with_copies(&note_id, answer, &[]) {
            Ok(_) => {
                log::info!(
                    "scratchpad: this node takes no copy of a reply for the app; sent without"
                );
                true
            }
            Err(e) => {
                log::warn!("scratchpad: acknowledging {note_id} again: {e}");
                self.pad.acks_out.insert(ack_id.to_owned(), note_id);
                false
            }
        }
    }
}
