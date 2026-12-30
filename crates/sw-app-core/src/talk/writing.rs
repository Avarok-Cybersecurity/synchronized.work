//! What the person writes: one note sealed to the machines they chose, and to this Person's
//! other apps, so that each shows the same conversation. The page keeps the text until the node
//! says it has the note, so nothing looks sent that may not be.

use citadel_app_sdk_types::calls::conversation::ConversationComposer;
use data_encoding::HEXLOWER;
use sw_crypto::kid_of;
use sw_model::Cid;
use sw_model::space::own_space;
use sw_protocol::body::Audience;
use sw_protocol::pad::{Place, Recipient, seal_text};
use sw_protocol::payload::pad::{STORAGE_FULL, pad_limits};
use sw_protocol::payload::{PadNote, PadReceipt, PadScope, PadText, Payload};
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;

use super::notes::Note;
use super::ports::{Drawn, System};
use super::{Out, Phase, Talk};

/// How long the node may take to say that it has a note.
const RECEIPT_MS: u64 = 10_000;
/// Notes a late answer is still taken for.
const LATE: usize = 16;
const MAYBE: &str = "It may have been sent: look for it here before you send it again.";
const UNLISTED: &str = "Waiting for synchronized.work to list this app";

/// A note on its way to the node.
#[derive(Debug)]
pub(super) struct Sending {
    id: String,
    note: Note,
    /// The page's number for it, until it was answered.
    send: Option<u32>,
    waited_ms: u64,
}

fn said(e: impl std::fmt::Debug) -> String {
    format!("It was not sent: {e:?}.")
}

impl Talk {
    pub(super) fn composer(&self) -> ConversationComposer {
        let why = if self.line.outbound.is_none() {
            "Not connected"
        } else if self.is_unknown() {
            "synchronized.work does not know this app"
        } else if self.line.retention_ms.is_none() || self.own_proof().is_none() {
            UNLISTED
        } else if self
            .devices
            .machines()
            .all(|(_, d)| d.signed_out_ms.is_some())
        {
            "No machine to write to"
        } else {
            return ConversationComposer::On {
                max_bytes: pad_limits::TEXT_BYTES as u32,
            };
        };
        ConversationComposer::Off { why: why.into() }
    }

    fn own_proof(&self) -> Option<&Vec<u8>> {
        match &self.phase {
            Phase::Signed { held, .. } => held.proof.as_ref(),
            _ => None,
        }
    }

    pub(super) fn write(&mut self, send: u32, to: &[String], text: &str, s: &mut dyn System) {
        match self.sealed(to, text.trim(), s) {
            Ok((id, note, bytes)) => {
                self.out.push(Out::Send(bytes));
                if self.sending.len() == LATE {
                    self.sending.remove(0);
                }
                self.sending.push(Sending {
                    id,
                    note,
                    send: Some(send),
                    waited_ms: 0,
                });
            }
            Err(why) => self.answer(send, Some(why)),
        }
    }

    fn sealed(
        &mut self,
        to: &[String],
        text: &str,
        system: &mut dyn System,
    ) -> Result<(String, Note, Vec<u8>), String> {
        if text.is_empty() {
            return Err("There is nothing to send.".into());
        }
        let max = pad_limits::TEXT_BYTES;
        if text.len() > max {
            return Err(format!(
                "A note holds {max} bytes, and this has {}.",
                text.len()
            ));
        }
        let to = self.recipients(to)?;
        let (Phase::Signed { held, .. }, Some(outbound)) = (&self.phase, &mut self.line.outbound)
        else {
            return Err("Not connected. It was not sent.".into());
        };
        let (Some(proof), Some(retention)) = (&held.proof, self.line.retention_ms) else {
            return Err(format!("{UNLISTED}. It was not sent."));
        };
        let mut drawn = Drawn::draw(system).map_err(said)?;
        let project = own_space(&held.me);
        let kid = kid_of(held.keys.sign.public_key());
        let place = Place {
            project: &project,
            writer: &kid,
            about: None,
        };
        let body = PadText {
            body: text.to_owned(),
            refs: Vec::new(),
        };
        let sealed_to: Vec<Recipient<'_>> = to
            .iter()
            .map(|(cid, seal_pk)| Recipient { cid: *cid, seal_pk })
            .collect();
        let bound = body.bound(place).map_err(said)?;
        let body = seal_text(&bound, &sealed_to, &mut drawn).map_err(said)?;
        let payload = Payload::PadNote(PadNote {
            project: project.clone(),
            scope: PadScope::All,
            to: Vec::new(),
            body,
            proof: Bytes(proof.clone()),
        });
        let (at_ms, exp_ms) = (self.now.ms, self.now.ms.saturating_add(retention));
        let key = &held.keys.sign;
        let bytes = outbound
            .sign_until(key, Audience::Node, payload, at_ms, exp_ms, &mut drawn)
            .map_err(said)?;
        let id = match SwMessage::from_bytes(&bytes).map_err(said)? {
            SwMessage::Signed { signed, .. } => signed.signal_id().map_err(said)?,
            SwMessage::Unsigned(_) => return Err(said("unsigned")),
        };
        let note = Note {
            from: HEXLOWER.encode(&kid),
            agent: None,
            own: true,
            to: to.into_iter().map(|(cid, _)| cid).collect(),
            agents: Vec::new(),
            at_ms,
            exp_ms,
            text: text.to_owned(),
            answers: Vec::new(),
        };
        Ok((HEXLOWER.encode(&id), note, bytes))
    }

    /// The machines chosen, then this Person's other apps as far as there is room.
    fn recipients(&self, to: &[String]) -> Result<Vec<(Cid, Vec<u8>)>, String> {
        if to.is_empty() {
            return Err("Choose at least one machine.".into());
        }
        let mut out: Vec<(Cid, Vec<u8>)> = Vec::new();
        for kid in to {
            let device = self.devices.get(kid).filter(|d| !d.app);
            let device = device.ok_or("One of these is not a machine of yours.")?;
            if device.signed_out_ms.is_some() {
                return Err(format!("{} is signed out.", self.devices.name(kid)));
            }
            out.push((device.cid, device.seal_pk.clone()));
        }
        if out.len() > pad_limits::KEYS {
            return Err(format!(
                "One note goes to at most {} machines.",
                pad_limits::KEYS
            ));
        }
        let apps = self.devices.apps().map(|(_, d)| d);
        let apps = apps.filter(|d| d.signed_out_ms.is_none());
        out.extend(apps.map(|d| (d.cid, d.seal_pk.clone())));
        out.truncate(pad_limits::KEYS);
        Ok(out)
    }

    /// The node stored a note, or did not and why.
    pub(super) fn receipt(&mut self, r: &PadReceipt) {
        let id = HEXLOWER.encode(&r.id);
        let Some(i) = self.sending.iter().position(|s| s.id == id) else {
            return;
        };
        let sending = self.sending.remove(i);
        if r.stored {
            self.notes.insert(&sending.id, sending.note);
            self.save.changed();
        }
        let refused = (!r.stored).then(|| refusal(r.reason.as_deref()));
        if let Some(send) = sending.send {
            self.answer(send, refused);
        }
    }

    pub(super) fn awaits_a_receipt(&self) -> bool {
        self.sending.iter().any(|s| s.send.is_some())
    }

    pub(super) fn wait_for_receipts(&mut self, ms: u64) {
        for s in &mut self.sending {
            s.waited_ms = s.waited_ms.saturating_add(ms);
        }
        self.give_up(RECEIPT_MS, "synchronized.work did not answer.");
    }

    pub(super) fn connection_dropped(&mut self) {
        self.give_up(0, "The connection dropped.");
    }

    fn give_up(&mut self, after_ms: u64, why: &str) {
        let late = self.sending.iter_mut().filter(|s| s.waited_ms >= after_ms);
        let sends: Vec<u32> = late.filter_map(|s| s.send.take()).collect();
        for send in sends {
            self.answer(send, Some(format!("{why} {MAYBE}")));
        }
    }

    pub(super) fn answer(&mut self, send: u32, refused: Option<String>) {
        self.out.push(Out::Answer { send, refused });
    }
}

/// The node's reason (`sw-node`: `PadRefusal`), in words.
fn refusal(reason: Option<&str>) -> String {
    match reason {
        Some("RateLimited") => "Too many notes in a short time. Wait a little, then send it.",
        Some("PendingFull") => {
            "Too many of your notes wait for an acknowledgement. Send it when some have one."
        }
        Some(STORAGE_FULL) => "Your notes fill the room synchronized.work has for you.",
        Some("BadRecipients") => "One of these machines signed out just now. Choose again.",
        Some(other) => return format!("synchronized.work refused it ({other})."),
        None => "synchronized.work refused it.",
    }
    .into()
}
