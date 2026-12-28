//! The scratchpad requests answered at once: inbox, policy and trust.

use serde_json::{Value, json};
use sw_protocol::body::Audience;
use sw_protocol::payload::{PadPolicy, Payload};

use super::{Daemon, now_ms};
use crate::pad::event::render;

impl Daemon {
    pub(super) fn pad_answer(&mut self, request: crate::ipc::Request) -> Result<Value, String> {
        use crate::ipc::Request as R;
        match request {
            R::PadInbox { project } => {
                let keep = |p: &str| project.as_deref().is_none_or(|want| want == p);
                let own = self.own_id();
                let mut pending = Vec::new();
                for rec in self.pad.events.clone() {
                    let live = self
                        .pad
                        .received
                        .get(&rec.note_id)
                        .is_some_and(|n| !n.acked && keep(&n.project));
                    if live && let Some(e) = render(&self.pad, &rec, &own) {
                        pending.push(e);
                    }
                }
                let sent: Vec<Value> = self.pad.sent.iter().filter(|(_, s)| keep(&s.project))
                    .map(|(id, s)| json!({"note_id": id, "project": s.project, "to": s.to, "stored": s.stored, "acks": s.acks, "body": s.body}))
                    .collect();
                Ok(json!({ "pending": pending, "sent": sent, "cursor": self.pad.next_cursor }))
            }
            R::PadAck { note_id, reply } => self.pad_ack(&note_id, reply),
            R::PadPolicy {
                project,
                retention_hours,
            } => {
                let payload = Payload::PadPolicy(PadPolicy {
                    project,
                    retention_ms: retention_hours * 3_600_000,
                });
                let outbound = self
                    .outbound
                    .as_mut()
                    .ok_or("not connected to the node yet")?;
                let bytes = outbound
                    .sign(
                        &self.keys.sign,
                        Audience::Node,
                        payload,
                        now_ms(),
                        &mut self.entropy,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                self.send(bytes);
                Ok(json!({ "sent": true }))
            }
            R::PadTrust { id_fp, label } => {
                sw_model::IdFp::parse(&id_fp).map_err(|_| "not an id_fp")?;
                match label {
                    Some(l) => self.pad.trusted.insert(id_fp.clone(), l),
                    None => self.pad.trusted.remove(&id_fp),
                };
                self.save_pad();
                Ok(json!({ "trusted": self.pad.trusted }))
            }
            R::PadTrustOwn { on } => {
                self.pad.own_handoffs = on;
                self.save_pad();
                Ok(json!({ "own_devices_may_hand_off": on }))
            }
            _ => Err("not a scratchpad request".into()),
        }
    }
}
