//! Reading back what the node sent, acknowledging it, and signing a Device out.

use std::collections::BTreeMap;

use sw_crypto::kid_of;
use sw_model::Cid;
use sw_model::membership::{Stand, Statement};
use sw_protocol::payload::{Members, PadAck, Payload, SignOut};
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;

use super::{HOUR, Pad};

pub fn sw_node_cid(proof: &[u8]) -> Cid {
    let SwMessage::Signed { signed, .. } = SwMessage::from_bytes(proof).unwrap() else {
        unreachable!()
    };
    sw_protocol::body::Body::from_bytes(&signed.body.0)
        .unwrap()
        .from
}

pub fn id_of(bytes: &[u8]) -> [u8; 32] {
    let SwMessage::Signed { signed, .. } = SwMessage::from_bytes(bytes).unwrap() else {
        unreachable!()
    };
    signed.signal_id().unwrap()
}

/// The `PAD_RECEIPT`s among what was sent: (to, stored, reason).
pub fn receipts(sent: &[(Cid, Vec<u8>)]) -> Vec<(Cid, bool, Option<String>)> {
    sent.iter()
        .filter_map(|(to, b)| match SwMessage::from_bytes(b).ok()? {
            SwMessage::Unsigned(Payload::PadReceipt(r)) => Some((*to, r.stored, r.reason)),
            _ => None,
        })
        .collect()
}

/// The Devices that were sent `bytes`.
pub fn reached(sent: &[(Cid, Vec<u8>)], bytes: &[u8]) -> Vec<Cid> {
    sent.iter()
        .filter(|(_, b)| b == bytes)
        .map(|(c, _)| *c)
        .collect()
}

/// The `PAD_DIRECTORY` answers among what was sent: (to, project, Devices listed).
pub fn directories(sent: &[(Cid, Vec<u8>)]) -> Vec<(Cid, String, usize)> {
    sent.iter()
        .filter_map(|(to, b)| match SwMessage::from_bytes(b).ok()? {
            SwMessage::Unsigned(Payload::PadDirectory(d)) => {
                let n = d.members?.iter().map(|m| m.proofs.len()).sum();
                Some((*to, d.project, n))
            }
            _ => None,
        })
        .collect()
}

impl Pad {
    /// What `who` signs about `project`: it lets `ins` in, having read the removals `read`, and
    /// takes `outs` out.
    pub fn members(
        &self,
        project: &str,
        who: u8,
        read: &[(u8, u64)],
        seq: u64,
        ins: &[u8],
        outs: &[u8],
    ) -> Members {
        let kid = |d: u8| kid_of(self.dev(d).sign.public_key());
        let read: BTreeMap<_, _> = read.iter().map(|(d, at)| (kid(*d), *at)).collect();
        let let_in = Stand {
            read: Some(read),
            out_at: 0,
        };
        let out = Stand {
            read: None,
            out_at: seq,
        };
        let ins = ins.iter().map(|m| (self.dev(*m).id_fp(), let_in.clone()));
        let outs = outs.iter().map(|m| (self.dev(*m).id_fp(), out.clone()));
        let people = ins.chain(outs).collect();
        let statement = Statement { seq, people };
        Members::new(project.into(), &statement, self.dev(who).proof.clone()).unwrap()
    }

    /// The 26 with which `by` signs `who` out.
    pub fn sign_out(&mut self, by: u8, who: u8) -> Vec<u8> {
        let payload = Payload::SignOut(SignOut {
            kid: kid_of(self.dev(who).sign.public_key()),
            target: Bytes(self.dev(who).proof.clone()),
            proof: Bytes(self.dev(by).proof.clone()),
        });
        self.signed(by, payload, 60_000)
    }
    pub fn ack(&mut self, who: u8, note_id: [u8; 32]) -> Vec<u8> {
        self.ack_in("p", who, note_id)
    }

    pub fn ack_in(&mut self, project: &str, who: u8, note_id: [u8; 32]) -> Vec<u8> {
        let proof = Bytes(self.dev(who).proof.clone());
        let payload = Payload::PadAck(PadAck {
            project: project.into(),
            note_id,
            reply: None,
            proof,
        });
        self.signed(who, payload, HOUR)
    }
}
