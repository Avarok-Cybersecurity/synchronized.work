//! The scratchpad requests answered at once: inbox, policy and trust.

use serde_json::{Value, json};
use sw_protocol::agent::AgentName;
use sw_protocol::body::Audience;
use sw_protocol::payload::{PadPolicy, Payload};

use super::{Daemon, now_ms};
use crate::bell::waiting::Looked;

/// Told with every change of whom this Device trusts.
const TRUST_COVERS: &str = "What agents on their machines write. Never what is written in their synchronized.work app: that stays untrusted.";

impl Daemon {
    pub(super) fn pad_answer(
        &mut self,
        who: Option<AgentName>,
        request: crate::ipc::Request,
    ) -> Result<Value, String> {
        use crate::ipc::Request as R;
        match request {
            R::PadInbox { project } => {
                let shown = self.pad_inbox(project.as_deref(), who.as_ref());
                // One project's part of it is not all that waits.
                if project.is_none() {
                    self.looked(who.as_ref(), Looked::Inbox);
                }
                Ok(shown)
            }
            R::PadAck { note_id, reply } => self.pad_ack(&note_id, reply, who),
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
                Ok(json!({ "trusted": self.pad.trusted, "covers": TRUST_COVERS }))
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
