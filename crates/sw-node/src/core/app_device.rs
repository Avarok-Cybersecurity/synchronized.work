//! What a Device signed in for the app (`synchronized.work`) may send: it reads what it is a
//! member of, writes notes, and renews its own enrolment. Everything else is refused, so a
//! type added later is refused too until it is listed here.

use sw_model::{Cid, EndpointKind};
use sw_protocol::gate::{SignedInFor, Verified};
use sw_protocol::payload::{EnrolOp, Payload};

use super::{NodeCore, NodeRefusal, PadRefusal};

impl NodeCore {
    pub(super) fn app_may_ask(&self, cid: Cid, asked: &Payload) -> Result<(), NodeRefusal> {
        let listed = matches!(
            asked,
            Payload::Hello(_) | Payload::Subscribe(_) | Payload::PadDirectory(_)
        );
        (listed || !self.pad.proofs.is_app(cid))
            .then_some(())
            .ok_or(NodeRefusal::NotForAnApp)
    }

    /// The same for a signed message. An assertion for the app enrols a Device and nothing
    /// else, whoever its key was before.
    pub(super) fn app_may_sign(&self, v: &Verified) -> Result<(), NodeRefusal> {
        let vouched = v.sign_in.as_ref().map(|c| SignedInFor::of(&c.aud));
        let app = match vouched {
            Some(what) => what == Some(SignedInFor::App),
            None => self.pad.proofs.is_app(v.body.from),
        };
        if !app {
            return Ok(());
        }
        match &v.body.payload {
            Payload::PadNote(_) => Ok(()),
            Payload::Enrol(e)
                if vouched.is_some()
                    && e.op == EnrolOp::Enrol
                    && e.kind == Some(EndpointKind::Device) =>
            {
                Ok(())
            }
            Payload::PadAck(_) | Payload::WorkBoard(_) => Err(PadRefusal::NotForAnApp.into()),
            _ => Err(NodeRefusal::NotForAnApp),
        }
    }
}
