//! Sealing a note to the Devices chosen for it, and keeping what was sent.

use serde_json::json;
use sw_protocol::body::Audience;
use sw_protocol::gate::BoundDevice;
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::{PadDirectory, PadNote, PadScope, PadText, Payload};
use sw_protocol::wire::Bytes;

use super::pad_in::signal_hex;
use super::{Daemon, now_ms};
use crate::pad::state::Sent;

impl Daemon {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn store_note(
        &mut self,
        d: &PadDirectory,
        (scope, listed): (PadScope, Vec<sw_model::IdFp>),
        devices: &[BoundDevice],
        owed: Vec<String>,
        text: PadText,
        sealed_to: serde_json::Value,
        retention: u64,
    ) -> Result<serde_json::Value, String> {
        let recipients: Vec<Recipient<'_>> = devices
            .iter()
            .map(|b| Recipient {
                cid: b.cid,
                seal_pk: &b.seal_pk,
            })
            .collect();
        let bound = self.bound(text.clone(), &d.project, None)?;
        let body =
            seal_text(&bound, &recipients, &mut self.entropy).map_err(|e| format!("{e:?}"))?;
        let proof = self.own_proof()?;
        let note = PadNote {
            project: d.project.clone(),
            scope,
            to: listed,
            body,
            proof: Bytes(proof),
        };
        let now = now_ms();
        let outbound = self
            .outbound
            .as_mut()
            .ok_or("not connected to the node yet")?;
        let bytes = outbound
            .sign_until(
                &self.keys.sign,
                Audience::Node,
                Payload::PadNote(note),
                now,
                now + retention,
                &mut self.entropy,
            )
            .map_err(|e| format!("{e:?}"))?;
        let id = signal_hex(&bytes)?;
        let sent = Sent {
            project: d.project.clone(),
            to: owed,
            body: text.body,
            refs: text.refs,
            at: now,
            exp: now + retention,
            acks: Vec::new(),
            stored: None,
        };
        self.pad.sent.insert(id.clone(), sent);
        self.save_pad();
        self.send(bytes);
        Ok(json!({ "note_id": id, "sealed_to_devices": sealed_to, "expires_at": now + retention }))
    }
}
