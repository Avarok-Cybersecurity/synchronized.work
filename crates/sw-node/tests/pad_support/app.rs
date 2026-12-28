//! Alice's app: a Device of hers that signed in for `synchronized.work`.

use sw_protocol::gate::SignedInFor;
use sw_protocol::pad::seal_text;
use sw_protocol::payload::{PadAck, PadText, Payload};
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::PadDevice;

use super::{HOUR, NOW, Pad};

/// Its number in [`Pad::dev`], and its account.
pub const APP: u8 = 7;
pub const APP_CID: u64 = 107;

pub fn app_device() -> PadDevice {
    PadDevice::signed_in_for(SignedInFor::App, 1, 17, APP_CID, NOW)
}

impl Pad {
    /// `who`'s ack of `note_id` with a reply sealed to `to`.
    pub fn reply_in(&mut self, project: &str, who: u8, note_id: [u8; 32], to: &[u8]) -> Vec<u8> {
        let text = PadText {
            body: "taking them".into(),
            refs: vec![],
        };
        let recipients = self.recipients(to);
        let reply = seal_text(&text, &recipients, &mut LabelledEntropy::new("r")).unwrap();
        let payload = Payload::PadAck(PadAck {
            project: project.into(),
            note_id,
            reply: Some(reply),
            proof: Bytes(self.dev(who).proof.clone()),
        });
        self.signed(who, payload, HOUR)
    }
}
