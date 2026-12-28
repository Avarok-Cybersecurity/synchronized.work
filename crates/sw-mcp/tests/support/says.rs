//! What a Device or the node says in the tests of a dishonest node.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use sw_model::IdFp;
use sw_model::membership::{Stand, Statement};
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;

use super::pad_sender::Alice;

/// `by` lets `ins` into `p`, having read the removals `read`, and takes `outs` out.
pub fn list(
    by: &Alice,
    read: &[([u8; 32], u64)],
    seq: u64,
    ins: &[&IdFp],
    outs: &[&IdFp],
) -> Vec<u8> {
    let let_in = Stand {
        read: Some(read.iter().copied().collect()),
        out_at: 0,
    };
    let out = Stand {
        read: None,
        out_at: seq,
    };
    let ins = ins.iter().map(|p| ((*p).clone(), let_in.clone()));
    let outs = outs.iter().map(|p| ((*p).clone(), out.clone()));
    let people = ins.chain(outs).collect();
    let list = Members::new("p".into(), &Statement { seq, people }, by.proof.clone());
    by.signed(Payload::Members(list.unwrap()), next_nonce())
}

pub fn joined(by: &Alice, owner: &IdFp) -> Vec<u8> {
    let joined = Payload::Joined(Joined {
        project: "p".into(),
        owner: owner.clone(),
        proof: Bytes(by.proof.clone()),
    });
    by.signed(joined, next_nonce())
}

/// One request to join `p`, as the node shows it.
pub fn pending(person: &IdFp) -> PendingJoin {
    PendingJoin {
        request_id: [9; 32],
        project: "p".into(),
        task_id: "p".into(),
        person: person.clone(),
        display: "x".into(),
        at: 1,
    }
}

pub fn join_pending(requests: Vec<PendingJoin>) -> Vec<u8> {
    SwMessage::Unsigned(Payload::JoinPending(JoinPending {
        project: None,
        requests: Some(requests),
    }))
    .to_bytes()
    .unwrap()
}

pub fn id_of(sent: &[u8]) -> [u8; 32] {
    let Ok(SwMessage::Signed { signed, .. }) = SwMessage::from_bytes(sent) else {
        unreachable!()
    };
    signed.signal_id().unwrap()
}

/// The node's answer to the write `sent`: stored, or no room for it.
pub fn receipt(sent: &[u8], stored: bool) -> Vec<u8> {
    receipt_saying(sent, (!stored).then_some(pad::STORAGE_FULL))
}

/// The same: stored, unless `refused` says why not.
pub fn receipt_saying(sent: &[u8], refused: Option<&str>) -> Vec<u8> {
    let Ok(SwMessage::Signed { typ, .. }) = SwMessage::from_bytes(sent) else {
        unreachable!()
    };
    let receipt = PadReceipt {
        project: "p".into(),
        id: id_of(sent),
        typ,
        stored: refused.is_none(),
        reason: refused.map(str::to_owned),
    };
    SwMessage::Unsigned(Payload::PadReceipt(receipt))
        .to_bytes()
        .unwrap()
}

pub fn no_room_for(sent: &[u8]) -> Vec<u8> {
    receipt(sent, false)
}

/// Different for every message of a test.
fn next_nonce() -> u8 {
    static NEXT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(100);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// `by`'s order that signs `target` out.
pub fn sign_out(by: &Alice, target: &Alice) -> Vec<u8> {
    sign_out_of(by, target.kid(), &target.proof)
}

pub fn sign_out_of(by: &Alice, kid: [u8; 32], target: &[u8]) -> Vec<u8> {
    let (target, proof) = (Bytes(target.to_vec()), Bytes(by.proof.clone()));
    by.signed(
        Payload::SignOut(SignOut { kid, target, proof }),
        next_nonce(),
    )
}

/// The text of the relayed `note`, signed and sent by `by` as a note of their own to `project`.
pub fn copied(note: &[u8], by: &Alice, project: &str) -> Vec<u8> {
    let Payload::PadNote(mut n) = super::device::signed(note).1.payload else {
        unreachable!()
    };
    n.project = project.into();
    n.proof = Bytes(by.proof.clone());
    by.signed(Payload::PadNote(n), next_nonce())
}
