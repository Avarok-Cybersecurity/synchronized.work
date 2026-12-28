//! Sealing a note to the Devices chosen for it, and keeping what was sent.

use serde_json::json;
use sw_protocol::agent::AgentName;
use sw_protocol::body::Audience;
use sw_protocol::gate::BoundDevice;
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::{PadNote, PadScope, PadText, Payload};
use sw_protocol::wire::Bytes;

use super::pad_in::signal_hex;
use super::{Daemon, now_ms};
use crate::pad::state::Sent;

/// A note and the Devices chosen for it.
pub(super) struct Outgoing {
    pub(super) project: String,
    pub(super) scope: PadScope,
    /// The people it is for, where that is not everybody.
    pub(super) to: Vec<sw_model::IdFp>,
    pub(super) devices: Vec<BoundDevice>,
    /// Who owes an ack ([`Sent::to`]).
    pub(super) owed: Vec<String>,
    /// As its writer wrote it, and as it is sealed: with the agents it is from and for.
    pub(super) text: PadText,
    pub(super) named: PadText,
    pub(super) by: Option<AgentName>,
}

/// The same, signed: its id, its bytes, and when it was signed and ends.
pub(super) struct SignedNote {
    pub(super) id: String,
    pub(super) bytes: Vec<u8>,
    pub(super) at: u64,
    pub(super) exp: u64,
}

impl Daemon {
    pub(super) fn store_note(
        &mut self,
        note: Outgoing,
        retention: u64,
    ) -> Result<serde_json::Value, String> {
        let signed = self.signed_note(&note, retention)?;
        self.keep_sent(note, &signed);
        self.save_pad();
        self.send(signed.bytes);
        Ok(json!({ "note_id": signed.id, "expires_at": signed.exp }))
    }

    pub(super) fn keep_sent(&mut self, note: Outgoing, signed: &SignedNote) {
        let sent = Sent {
            project: note.project,
            to: note.owed,
            body: note.text.body,
            refs: note.text.refs,
            at: signed.at,
            exp: signed.exp,
            acks: Vec::new(),
            agent: note.by.map(|a| a.to_string()),
            stored: None,
        };
        self.pad.sent.insert(signed.id.clone(), sent);
    }

    pub(super) fn signed_note(
        &mut self,
        note: &Outgoing,
        retention: u64,
    ) -> Result<SignedNote, String> {
        let to: Vec<Recipient<'_>> = note
            .devices
            .iter()
            .map(|b| Recipient {
                cid: b.cid,
                seal_pk: &b.seal_pk,
            })
            .collect();
        let bound = self.bound(note.named.clone(), &note.project, None)?;
        let body = seal_text(&bound, &to, &mut self.entropy).map_err(|e| format!("{e:?}"))?;
        let payload = Payload::PadNote(PadNote {
            project: note.project.clone(),
            scope: note.scope,
            to: note.to.clone(),
            body,
            proof: Bytes(self.own_proof()?),
        });
        let at = now_ms();
        let exp = at + retention;
        let outbound = self
            .outbound
            .as_mut()
            .ok_or("not connected to the node yet")?;
        let bytes = outbound
            .sign_until(
                &self.keys.sign,
                Audience::Node,
                payload,
                at,
                exp,
                &mut self.entropy,
            )
            .map_err(|e| format!("{e:?}"))?;
        let id = signal_hex(&bytes)?;
        Ok(SignedNote { id, bytes, at, exp })
    }
}
