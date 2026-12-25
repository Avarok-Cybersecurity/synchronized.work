//! Sealing a note to the Devices chosen for it, and keeping what was sent. A note for one's
//! own other Devices is chosen here too.

use serde_json::json;
use sw_protocol::body::Audience;
use sw_protocol::gate::BoundDevice;
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::{PadDirectory, PadNote, PadScope, PadText, Payload};
use sw_protocol::wire::Bytes;

use super::devices::{kid, name_among};
use super::pad_in::signal_hex;
use super::{Daemon, now_ms};
use crate::pad::state::{Sent, device_party};

impl Daemon {
    /// A note for this Person's own other Devices: all of them, or the ones named.
    pub(super) fn post_own(
        &mut self,
        d: &PadDirectory,
        to: Option<Vec<String>>,
        text: PadText,
    ) -> Result<serde_json::Value, String> {
        let retention = d.retention_ms.ok_or("no retention for one's own notes")?;
        let mine = self.own_roster().to_vec();
        let devices: Vec<BoundDevice> = match &to {
            None => mine
                .iter()
                .filter(|b| Some(b.cid) != self.cid)
                .cloned()
                .collect(),
            Some(names) => names
                .iter()
                .map(|n| {
                    let wanted = self.device_named(n)?;
                    let there = mine.iter().find(|b| kid(b) == wanted).cloned();
                    there.ok_or_else(|| format!("the node does not list {n:?} now"))
                })
                .collect::<Result<_, _>>()?,
        };
        if devices.is_empty() {
            return Err(
                "you are signed in on no other device yet; run the same setup there".into(),
            );
        }
        if devices.iter().any(|b| Some(b.cid) == self.cid) {
            return Err("that is this device".into());
        }
        let owed = devices
            .iter()
            .map(|b| device_party(b.id_fp.as_str(), b.cid))
            .collect();
        let names: Vec<String> = devices.iter().map(|b| name_among(b, &mine)).collect();
        let scope = (PadScope::All, Vec::new());
        self.store_note(d, scope, &devices, owed, text, json!(names), retention)
    }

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
