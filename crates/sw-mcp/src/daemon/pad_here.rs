//! The agents on this Device: who runs, what they are called, and the notes they leave each
//! other. Such a note is delivered here at once; it goes to the node only as a copy for the app.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use sw_protocol::agent::{AgentAt, AgentName, Named};
use sw_protocol::payload::PadText;

use super::apps::is_app;
use super::pad_seal::Outgoing;
use super::{Daemon, now_ms};
use crate::pad::state::{AckRec, DeviceKind, Received, Sender, device_party};

/// A session renews its name every minute; one that stopped without a word is gone after this.
const LEASE_MS: u64 = 180_000;

impl Daemon {
    pub(super) fn agent_here(
        &mut self,
        id: &str,
        name: &str,
        had: Option<&str>,
    ) -> Result<Value, String> {
        let wanted: AgentName = name.parse()?;
        let had: Option<AgentName> = had.map(str::parse).transpose()?;
        let name = self
            .here
            .hold(id, &wanted, had.as_ref(), now_ms(), LEASE_MS);
        Ok(json!({ "name": name.as_str() }))
    }

    /// The agents that run here: sessions, and whoever waits under a name.
    pub(super) fn names_here(&self) -> BTreeSet<String> {
        let mut names = self.here.names(now_ms());
        let waiting = self.pad_waiters.iter().filter(|w| !w.reply.is_closed());
        names.extend(waiting.filter_map(|w| w.name.as_ref().map(ToString::to_string)));
        names
    }

    /// `text` naming the agent it is from, if that has a name, and the ones it is for.
    pub(super) fn naming(&self, text: &PadText, by: Option<&AgentName>, to: &[AgentAt]) -> PadText {
        let kid = sw_crypto::kid_of(self.keys.sign.public_key());
        let from = by.map(|a| AgentAt::new(&self.config.device_slug, &kid, a.clone()));
        text.clone().naming(&Named {
            from,
            to: to.to_vec(),
        })
    }

    pub(super) fn own_party(&self) -> Option<String> {
        self.cid.map(|cid| device_party(&self.own_id(), cid))
    }

    /// Hands `note` to the agent `to` on this Device, and a copy to the app if there is one.
    pub(super) fn leave_here(
        &mut self,
        note: Outgoing,
        to: &AgentName,
        retention: u64,
    ) -> Result<Value, String> {
        let signed = self.signed_note(&note, retention)?;
        let received = Received {
            project: note.project.clone(),
            from: Sender {
                id_fp: self.own_id(),
                device_cid: self.cid.ok_or("not connected to the node yet")?,
                device: Some(self.config.device_slug.clone()),
                seal_pk: String::new(),
                kid: Some(self.own_kid()),
                device_kind: Some(DeviceKind::ThisMachine),
            },
            body: note.text.body.clone(),
            refs: note.text.refs.clone(),
            at: signed.at,
            exp: signed.exp,
            received_at: signed.at,
            acked: false,
            confirmed: true,
            for_agents: vec![to.to_string()],
            from_agent: note.by.as_ref().map(ToString::to_string),
            answered_by: None,
        };
        let limits = self.pad_limits();
        self.pad
            .note_in(&signed.id, received, limits)
            .map_err(|e| format!("this device takes no more notes now: {e:?}"))?;
        let copied = note.devices.iter().any(is_app);
        self.keep_sent(note, &signed);
        if copied {
            self.send(signed.bytes);
        }
        self.save_pad();
        self.wake_pad();
        Ok(json!({ "note_id": signed.id, "expires_at": signed.exp }))
    }

    /// Records the answer to a note another agent left here; whether the node has the note.
    pub(super) fn answer_here(
        &mut self,
        note_id: &str,
        reply: Option<String>,
        by: Option<&AgentName>,
    ) -> Result<bool, String> {
        let sent = self.pad.sent.get(note_id).ok_or("no such note here")?;
        let (exp, at_node) = (sent.exp, sent.stored == Some(true));
        let ack = AckRec {
            by: self.own_party().ok_or("not connected to the node yet")?,
            device: Some(self.config.device_slug.clone()),
            device_kind: Some(DeviceKind::ThisMachine),
            agent: by.map(ToString::to_string),
            at: now_ms(),
            reply,
        };
        self.pad
            .ack_in(&format!("here/{note_id}"), note_id, ack, exp)
            .map_err(|e| format!("{e:?}"))?;
        Ok(at_node)
    }

    /// The node's answer about a note left here: it is delivered, whatever the node says to the
    /// app's copy.
    pub(super) fn copy_receipt(&mut self, id: &str, stored: bool) -> bool {
        let party = self.own_party();
        let note = self.pad.sent.get_mut(id);
        let Some(s) = note.filter(|s| party.is_some_and(|p| s.to == [p])) else {
            return false;
        };
        s.stored = Some(stored);
        self.save_pad();
        true
    }
}
