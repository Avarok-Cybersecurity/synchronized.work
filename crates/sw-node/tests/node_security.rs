#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What the node refuses: signed-out Devices, keys of others, and more than anybody's share.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::space::own_space;
use sw_node::core::NodeRefusal;
use sw_protocol::WireError;
use sw_protocol::gate::Refusal;
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::limits::MESSAGE_BYTES;
use sw_protocol::payload::pad::pad_limits::{PROOFS_PER_MEMBER, SEALED_BYTES};
use sw_protocol::payload::*;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::PadDevice;

fn sign_out(w: &mut Pad, by: u8, who: u8) {
    let bytes = w.sign_out(by, who);
    w.raw(w.dev(by).cid, &bytes).unwrap();
}

/// The Device `who` under another Citadel account.
fn at(w: &Pad, who: u8, cid: u64) -> PadDevice {
    let d = w.dev(who);
    let mut twin = PadDevice::new(1, 15, cid, NOW + 1000);
    assert_eq!(twin.sign.public_key(), d.sign.public_key());
    twin.proof = twin.enrol_at(NOW + 1000, 77);
    twin
}

#[test]
fn one_key_cannot_have_two_accounts() {
    let mut w = Pad::standard();
    w.enrol(5);
    let twin = at(&w, 5, 205);
    w.online(205);
    assert_eq!(w.raw(205, &twin.proof), Err(NodeRefusal::KeyInUse));
    let again = w.e.enrol_at(NOW + 1000, 9);
    assert!(w.raw(105, &again).is_ok(), "control: the same account may");
}

#[test]
fn a_reply_does_not_reach_a_device_signed_out_since_it_wrote() {
    let mut w = Pad::standard();
    w.enrol(5);
    // Alice's second Device asks everybody in `p`.
    let question = w.note(5, &[2, 3], PadScope::All);
    w.raw(105, &question).unwrap();
    sign_out(&mut w, 1, 5);
    let sealed = |w: &Pad| {
        let to = [Recipient {
            cid: 105,
            seal_pk: w.e.kem.encapsulation_key(),
        }];
        let text = PadText {
            body: "the answer".into(),
            refs: vec![],
        };
        seal_text(&text, &to, &mut LabelledEntropy::new("r")).unwrap()
    };
    let ack = |w: &mut Pad, reply| {
        let payload = Payload::PadAck(PadAck {
            project: "p".into(),
            note_id: id_of(&question),
            reply,
            proof: Bytes(w.dev(2).proof.clone()),
        });
        w.signed(2, payload, HOUR)
    };
    let reply = sealed(&w);
    let with = ack(&mut w, Some(reply));
    let refused = receipts(&w.raw(102, &with).unwrap());
    assert_eq!(refused, vec![(102, false, Some("BadRecipients".into()))]);
    let plain = ack(&mut w, None);
    let sent = w.raw(102, &plain).unwrap();
    assert!(receipts(&sent)[0].1, "control: reading it is fine");
    assert!(reached(&sent, &plain).is_empty());
    assert!(reached(&w.online(105), &plain).is_empty(), "nor later");
}

#[test]
fn a_ciphertext_longer_than_any_text_is_no_message() {
    let mut w = Pad::standard();
    let text = PadText {
        body: "x".into(),
        refs: vec![],
    };
    let mut body = seal_text(
        &text,
        &w.recipients(&[2, 3]),
        &mut LabelledEntropy::new("b"),
    )
    .unwrap();
    let mut send = |w: &mut Pad, n: usize| {
        body.enc = Bytes(vec![7; n]);
        let payload = Payload::PadNote(PadNote {
            project: "p".into(),
            scope: PadScope::All,
            to: vec![],
            body: body.clone(),
            proof: Bytes(w.a.proof.clone()),
        });
        let bytes = w.signed(1, payload, HOUR);
        w.raw(101, &bytes)
    };
    assert!(
        receipts(&send(&mut w, SEALED_BYTES).unwrap())[0].1,
        "control"
    );
    let over = send(&mut w, SEALED_BYTES + 1);
    assert_eq!(
        over,
        Err(NodeRefusal::Gate(Refusal::Wire(WireError::Shape(
            "PadSealed"
        ))))
    );
    let huge = vec![0; MESSAGE_BYTES + 1];
    let refused = w.raw(101, &huge);
    assert_eq!(
        refused,
        Err(NodeRefusal::Wire(WireError::Length("message")))
    );
}

#[test]
fn a_person_stores_no_more_than_their_share_and_has_so_many_devices() {
    let mut w = Pad::standard();
    let mut rules = support::rules(&sw_testkit::pad::issuer());
    let own = own_space(&w.a.id_fp());
    let one = {
        w.enrol(5);
        w.note_in(&own, 1, &[5], PadScope::All)
    };
    rules.limits.pad_bytes_per_person = one.len() + 100;
    let mut node = sw_node::core::NodeCore::new(rules);
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    w.online(101);
    assert!(receipts(&w.raw(101, &one).unwrap())[0].1, "control");
    // Acknowledged or not, it is still stored.
    w.online(105);
    let ack = w.ack_in(&own, 5, id_of(&one));
    w.raw(105, &ack).unwrap();
    let two = w.note_in(&own, 1, &[5], PadScope::All);
    let refused = receipts(&w.raw(101, &two).unwrap());
    assert_eq!(refused, vec![(101, false, Some("StorageFull".into()))]);

    for i in 0..PROOFS_PER_MEMBER as u8 - 2 {
        let cid = 300 + u64::from(i);
        w.online(cid);
        let d = PadDevice::new(1, 100 + i, cid, NOW);
        w.raw(cid, &d.proof).unwrap();
    }
    w.online(400);
    let d = PadDevice::new(1, 200, 400, NOW);
    assert_eq!(
        w.raw(400, &d.proof),
        Err(NodeRefusal::CapReached("devices"))
    );
}

#[test]
fn a_signed_out_key_signs_nothing_and_is_not_enrolled_by_another() {
    let mut w = Pad::standard();
    w.enrol(5);
    sign_out(&mut w, 1, 5);
    let again = w.e.enrol_at(NOW + 1000, 9);
    w.online(105);
    assert_eq!(w.raw(105, &again), Err(NodeRefusal::SignedOut));
    let twin = at(&w, 5, 205);
    w.online(205);
    assert_eq!(w.raw(205, &twin.proof), Err(NodeRefusal::SignedOut));
    let note = w.note(5, &[2, 3], PadScope::All);
    assert!(w.raw(105, &note).is_err());
}
