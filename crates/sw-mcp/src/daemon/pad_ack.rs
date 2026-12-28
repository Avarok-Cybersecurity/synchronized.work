//! Acknowledging a note. Between one's own machines the app gets a copy of the reply. A node
//! from before the app takes a reply for the note's writer only; it is then sent once more
//! without the copies.

use data_encoding::BASE64URL_NOPAD;
use serde_json::{Value, json};
use sw_protocol::body::Audience;
use sw_protocol::gate::BoundDevice;
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::{PadAck, PadSealed, PadText, Payload};
use sw_protocol::wire::Bytes;

use super::pad::hex32;
use super::{Daemon, now_ms};
use crate::pad::state::Received;

/// What the node says to a reply sealed to a Device it does not take one for.
const BAD_RECIPIENTS: &str = "BadRecipients";

impl Daemon {
    pub(super) fn pad_ack(
        &mut self,
        note_id: &str,
        reply: Option<String>,
    ) -> Result<Value, String> {
        let copies = self.own_apps();
        self.ack_with_copies(note_id, reply, &copies)
    }

    fn ack_with_copies(
        &mut self,
        note_id: &str,
        reply: Option<String>,
        copies: &[BoundDevice],
    ) -> Result<Value, String> {
        let id = hex32(note_id)?;
        let note = self
            .pad
            .received
            .get(note_id)
            .cloned()
            .ok_or("no such note here")?;
        if note.acked {
            return Err("already acknowledged".into());
        }
        let own = note.project == self.own_project();
        let writer = note.from.device_cid;
        let copies: Vec<&BoundDevice> = copies.iter().filter(|a| own && a.cid != writer).collect();
        let proof = self.own_proof()?;
        let sealed = match &reply {
            Some(text) => Some(self.seal_reply(&note, &id, text.clone(), &copies)?),
            None => None,
        };
        let copied = sealed.is_some() && !copies.is_empty();
        let payload = Payload::PadAck(PadAck {
            project: note.project.clone(),
            note_id: id,
            reply: sealed,
            proof: Bytes(proof),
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
        let ack_id = super::pad_in::signal_hex(&bytes)?;
        if let Some(n) = self.pad.received.get_mut(note_id) {
            n.acked = true;
        }
        self.pad.acks_out.insert(ack_id.clone(), note_id.to_owned());
        if copied {
            self.copied_replies.insert(ack_id.clone(), reply);
        }
        self.save_pad();
        self.send(bytes);
        Ok(json!({ "acked": note_id, "ack_id": ack_id }))
    }

    fn seal_reply(
        &mut self,
        note: &Received,
        id: &[u8; 32],
        text: String,
        copies: &[&BoundDevice],
    ) -> Result<PadSealed, String> {
        let seal_pk = BASE64URL_NOPAD
            .decode(note.from.seal_pk.as_bytes())
            .map_err(|e| e.to_string())?;
        // The writer may have been signed out or removed since: ask who is there now.
        let there = self.roster.get(&note.project).is_some_and(|all| {
            all.iter()
                .any(|d| d.cid == note.from.device_cid && d.seal_pk == seal_pk)
        });
        if !there {
            return Err("the device that wrote this is not a confirmed member here (now); acknowledge it without a reply".into());
        }
        let mut to = vec![Recipient {
            cid: note.from.device_cid,
            seal_pk: &seal_pk,
        }];
        to.extend(copies.iter().map(|a| Recipient {
            cid: a.cid,
            seal_pk: &a.seal_pk,
        }));
        let text = PadText {
            body: text,
            refs: Vec::new(),
        };
        let text = self.bound(text, &note.project, Some(id))?;
        seal_text(&text, &to, &mut self.entropy).map_err(|e| format!("{e:?}"))
    }

    /// The node's answer to an ack that carried copies: `true` if it refused them and the ack
    /// is on its way again without.
    pub(super) fn sent_without_copies(&mut self, ack_id: &str, stored: bool, reason: &str) -> bool {
        let Some(reply) = self.copied_replies.remove(ack_id) else {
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
        match self.ack_with_copies(&note_id, reply, &[]) {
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
