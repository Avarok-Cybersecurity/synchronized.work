//! What the node sends the scratchpad: the member directory (which completes a post), notes
//! and acks (verified against their own proofs before anything is recorded or woken), and
//! receipts. Anything that fails a check is logged and dropped: nobody is woken by it.

use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use sw_model::space::owner_of;
use sw_protocol::gate::verify_pad;
use sw_protocol::pad::{Place, open_text};
use sw_protocol::payload::pad::STORAGE_FULL;
use sw_protocol::payload::{PadReceipt, PadScope, Payload};
use sw_protocol::signed::SwMessage;

use super::apps::{device_kind, is_app};
use super::{Daemon, now_ms};
use crate::adapters::CitadelIdentity;
use crate::pad::state::{AckRec, Received, Sender, device_party};
use crate::projects::Known;

/// Another's text, signed by who sent it as their own, or moved here from elsewhere.
const COPIED: &str = "its text was written by somebody else, or for another place";

pub(crate) fn signal_hex(bytes: &[u8]) -> Result<String, String> {
    match SwMessage::from_bytes(bytes).map_err(|e| format!("{e:?}"))? {
        SwMessage::Signed { signed, .. } => {
            Ok(HEXLOWER.encode(&signed.signal_id().map_err(|e| format!("{e:?}"))?))
        }
        SwMessage::Unsigned(_) => Err("not a signed message".into()),
    }
}

impl Daemon {
    pub(super) fn on_pad_receipt(&mut self, r: PadReceipt) {
        if !r.stored && r.typ == 27 && r.reason.as_deref() == Some(STORAGE_FULL) {
            self.no_room(&r.project);
        }
        if r.stored
            && r.typ == 27
            && let Some(known) = self.projects.projects.get_mut(&r.project)
        {
            known.at_node = true;
            self.save_projects();
        }
        if self.onboard_receipt(&r) || self.work_receipt(&r) {
            return;
        }
        let id = HEXLOWER.encode(&r.id);
        let reason = r.reason.unwrap_or_default();
        if self.hand_receipt(&id, r.stored, &reason) {
            return;
        }
        if r.stored {
            log::info!("scratchpad: the node stored {id}");
        } else {
            log::warn!("scratchpad: the node refused {id}: {reason}");
        }
        if self.copy_receipt(&id, r.stored) || self.sent_without_copies(&id, r.stored, &reason) {
            return;
        }
        if self.pad.receipt(&id, r.stored, reason, now_ms()).is_some() || r.stored {
            self.save_pad();
            self.wake_pad();
        }
    }

    /// A relayed 18 or 19: verified end to end, then recorded and woken, or dropped.
    pub(super) fn on_pad_signed(&mut self, bytes: &[u8]) {
        match self.pad_in(bytes) {
            Ok(event) => {
                if let Some(cursor) = event {
                    log::info!("scratchpad: event {cursor}");
                }
                self.save_pad();
                self.wake_pad();
            }
            Err(why) => log::warn!("scratchpad: refused a relayed message: {why}"),
        }
    }

    /// The event a relayed message makes, if it makes one.
    fn pad_in(&mut self, bytes: &[u8]) -> Result<Option<u64>, String> {
        let (Some(signed_in), Some(own_cid)) = (self.signed_in.clone(), self.cid) else {
            return Err("not signed in".into());
        };
        let now = now_ms();
        let message = SwMessage::from_bytes(bytes).map_err(|e| format!("{e:?}"))?;
        let (v, device) = verify_pad(&message, &signed_in.issuer_pk, &CitadelIdentity, now)
            .map_err(|e| format!("{e:?}"))?;
        let id = HEXLOWER.encode(&v.signal_id);
        let me = signed_in.id_fp;
        if self.is_signed_out(&device) {
            return Err("a signed-out device".into());
        }
        match v.body.payload {
            Payload::PadNote(n) => {
                if n.scope == PadScope::Members && !n.to.contains(&me) {
                    return Err("a note for other members".into());
                }
                if owner_of(&n.project).is_some_and(|p| p != me || device.id_fp != me) {
                    return Err("another person in a private space".into());
                }
                let known = self.projects.projects.get(&n.project);
                let confirmed = self.trusted(&n.project).contains(device.id_fp.as_str());
                if !confirmed && known.is_some_and(Known::is_listed) {
                    return Err("from somebody the owner did not let into the project".into());
                }
                let text =
                    open_text(&n.body, own_cid, &self.keys.kem).map_err(|e| format!("{e:?}"))?;
                let place = Place {
                    project: &n.project,
                    writer: &v.kid,
                    about: None,
                };
                let (text, named) = text.unbound(place).ok_or(COPIED)?.named(&v.kid);
                let here = named.to.iter().filter(|a| a.tag == self.keys.tag());
                let for_agents: Vec<String> = here.map(|a| a.agent.to_string()).collect();
                if for_agents.is_empty() && !named.to.is_empty() {
                    return Err("for an agent on another device".into());
                }
                let from = Sender {
                    id_fp: device.id_fp.as_str().to_owned(),
                    device_cid: device.cid,
                    device_kind: Some(device_kind(&device)),
                    device: Some(device.name),
                    seal_pk: BASE64URL_NOPAD.encode(&device.seal_pk),
                    kid: Some(HEXLOWER.encode(&v.kid)),
                };
                let r = Received {
                    project: n.project,
                    from,
                    body: text.body,
                    refs: text.refs,
                    at: v.body.iat,
                    exp: v.body.exp,
                    received_at: now,
                    acked: false,
                    confirmed,
                    for_agents,
                    from_agent: named.from.map(|a| a.agent.to_string()),
                    answered_by: None,
                };
                if let Some(taken) = self.hand_in(&id, &r) {
                    return taken.map(|()| None);
                }
                self.pad
                    .note_in(&id, r, self.pad_limits())
                    .map(Some)
                    .map_err(|e| format!("{e:?}"))
            }
            Payload::PadAck(_) if is_app(&device) => Err("an ack from an app".into()),
            Payload::PadAck(a) => {
                let note_id = HEXLOWER.encode(&a.note_id);
                if self.hand_had(&note_id, a.reply.is_none()) {
                    return Ok(None);
                }
                if v.body.iss == me && !self.pad.sent.contains_key(&note_id) {
                    // Another of this Person's Devices dealt with it.
                    let note = self.pad.received.get_mut(&note_id);
                    note.ok_or("an ack of an unknown note")?.acked = true;
                    return Ok(None);
                }
                let sent = self.pad.sent.get(&note_id);
                let sent = sent.ok_or("an ack of a note this Device did not send")?;
                let (exp, place) = (
                    sent.exp,
                    Place {
                        project: &sent.project,
                        writer: &v.kid,
                        about: Some(&a.note_id),
                    },
                );
                let (reply, agent) = match &a.reply {
                    Some(sealed) => {
                        let text = open_text(sealed, own_cid, &self.keys.kem)
                            .map_err(|e| format!("{e:?}"))?;
                        let (text, named) = text.unbound(place).ok_or(COPIED)?.named(&v.kid);
                        let agent = named.from.map(|a| a.agent.to_string());
                        // One that only says who acknowledged has no text.
                        let said = agent.is_none() || !text.body.is_empty();
                        (said.then_some(text.body), agent)
                    }
                    None => (None, None),
                };
                let ack = AckRec {
                    by: if v.body.iss == me {
                        device_party(me.as_str(), device.cid)
                    } else {
                        v.body.iss.as_str().to_owned()
                    },
                    device_kind: Some(device_kind(&device)),
                    device: Some(device.name),
                    agent,
                    at: v.body.iat,
                    reply,
                };
                self.pad
                    .ack_in(&id, &note_id, ack, exp)
                    .map(Some)
                    .map_err(|e| format!("{e:?}"))
            }
            _ => Err("not a scratchpad message".into()),
        }
    }
}
