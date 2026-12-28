#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What one Person may keep at the node, so that nobody fills it for the others: replies count
//! like notes, and Tasks have a bounded name and number.

mod pad_support;
mod support;

use pad_support::*;
use sw_crypto::kid_of;
use sw_model::space::own_space;
use sw_node::core::{Effect, NodeCore, NodeRefusal, PadRefusal};
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::*;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::{PadDevice, issuer};

/// Alice's note to her second Device, on a node with room for it and `more` bytes; her
/// second Device's reply; the receipt it gets.
fn reply_with_room(more: usize, total: bool) -> bool {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    w.enrol(5);
    let note = w.note_in(&own, 1, &[5], PadScope::All);
    let mut rules = support::rules(&issuer());
    let room = if total {
        &mut rules.limits.pad_bytes_total
    } else {
        &mut rules.limits.pad_bytes_per_person
    };
    *room = note.len() + more;
    let mut node = NodeCore::new(rules);
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    w.online(101);
    w.online(105);
    w.raw(101, &note).unwrap();
    let to = [Recipient {
        cid: 101,
        seal_pk: w.a.kem.encapsulation_key(),
    }];
    let text = PadText {
        body: "x".into(),
        refs: vec![],
    };
    let ack = Payload::PadAck(PadAck {
        project: own,
        note_id: id_of(&note),
        reply: Some(seal_text(&text, &to, &mut LabelledEntropy::new("r")).unwrap()),
        proof: Bytes(w.e.proof.clone()),
    });
    let ack = w.signed(5, ack, HOUR);
    receipts(&w.raw(105, &ack).unwrap())[0].1
}

#[test]
fn a_reply_counts_against_the_shares_like_a_note() {
    for total in [false, true] {
        assert!(!reply_with_room(100, total));
        assert!(reply_with_room(100 * 1024, total), "control: there is room");
    }
}

/// A node with `room` for the words on members, for each person or for all.
fn with_room(w: &mut Pad, room: usize, total: bool) {
    let mut rules = support::rules(&issuer());
    if total {
        rules.limits.pad_bytes_total = room;
    } else {
        rules.limits.pad_bytes_per_person = room;
    }
    let mut node = NodeCore::new(rules);
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    for cid in [101, 102, 103, 105] {
        w.online(cid);
    }
}

fn list(w: &mut Pad, who: u8, seq: u64, ins: &[u8], outs: &[u8]) -> Vec<u8> {
    let list = w.members("p", who, &[], seq, ins, outs);
    w.signed(who, Payload::Members(list), 60_000)
}

/// What a list that takes one member out may need.
const TO_TAKE_OUT: usize = 24 * 1024;

/// Kept for good, the owner's statements have a bounded share. Full, it still takes what takes
/// a member out, from any of her machines.
#[test]
fn a_full_share_of_member_lists_never_keeps_a_member_in() {
    for total in [false, true] {
        let mut w = Pad::standard();
        w.enrol(5);
        let first = list(&mut w, 1, 1, &[2, 3], &[]);
        w.raw(101, &first).unwrap();
        with_room(&mut w, first.len() + 2 * TO_TAKE_OUT, total);
        let full = Err(NodeRefusal::Pad(PadRefusal::StorageFull));
        let more = list(&mut w, 5, 1, &[2, 3], &[]);
        assert_eq!(w.raw(105, &more), full, "control");
        let invented = list(&mut w, 1, 2, &[2, 3], &[4]);
        assert_eq!(w.raw(101, &invented), full, "nobody is taken out by it");
        let removal = list(&mut w, 5, 2, &[], &[3]);
        let sent = w.raw(105, &removal).unwrap();
        assert!(reached(&sent, &removal).contains(&103), "Carol is out");
        let another = list(&mut w, 1, 3, &[2, 3, 4], &[]);
        assert_eq!(w.raw(101, &another), full, "what she left is used up");
        let refusal = NodeRefusal::Pad(PadRefusal::StorageFull);
        let receipt = w.node.refusal_receipt(101, &another, &refusal);
        let [Effect::Send { bytes, .. }] = &receipt[..] else {
            unreachable!()
        };
        let why = receipts(&[(101, bytes.clone())])[0].2.clone();
        assert_eq!(
            why.as_deref(),
            Some(pad::STORAGE_FULL),
            "as clients read it"
        );
        assert!(
            removal.len() + 100 * 64 < TO_TAKE_OUT,
            "with 100 more names"
        );
        let removal = list(&mut w, 1, 4, &[3], &[2]);
        let sent = w.raw(101, &removal).unwrap();
        assert!(reached(&sent, &removal).contains(&102), "Bob is out");
    }
}

/// The room may be gone altogether: others filled it, or the operator lowered the limit.
#[test]
fn a_removal_is_taken_with_no_room_at_all() {
    for total in [false, true] {
        let mut w = Pad::standard();
        let first = list(&mut w, 1, 1, &[2, 3], &[]);
        w.raw(101, &first).unwrap();
        with_room(&mut w, 1, total);
        let full = Err(NodeRefusal::Pad(PadRefusal::StorageFull));
        let more = list(&mut w, 1, 2, &[2, 3, 4], &[]);
        assert_eq!(w.raw(101, &more), full, "control");
        let removal = list(&mut w, 1, 3, &[2], &[3]);
        let sent = w.raw(101, &removal).unwrap();
        assert!(reached(&sent, &removal).contains(&103), "Carol is out");
    }
}

/// Somebody kept in by a Device that says to have read everything is not taken out by the
/// others: their lists cost room like any other, or there would be no end to them.
#[test]
fn a_removal_that_takes_nobody_out_needs_room() {
    let mut w = Pad::standard();
    w.enrol(5);
    let kept = w.members("p", 1, &[(5, u64::MAX)], 1, &[2, 3], &[]);
    let kept = w.signed(1, Payload::Members(kept), 60_000);
    w.raw(101, &kept).unwrap();
    with_room(&mut w, kept.len() + 2 * TO_TAKE_OUT, false);
    let empty = list(&mut w, 5, 2, &[], &[3]);
    let full = Err(NodeRefusal::Pad(PadRefusal::StorageFull));
    assert_eq!(w.raw(105, &empty), full);
}

/// A thief who writes all the time does not hold up a removal.
#[test]
fn a_removal_is_taken_however_much_its_person_wrote() {
    let mut w = Pad::standard();
    w.enrol(5);
    let mut seq = 0;
    let refused = loop {
        seq += 1;
        let next = list(&mut w, 1, seq, &[2, 3], &[]);
        if let Err(refused) = w.raw(101, &next) {
            break refused;
        }
    };
    assert_eq!(refused, NodeRefusal::RateLimited);
    let removal = list(&mut w, 5, 1, &[], &[3]);
    w.raw(105, &removal).unwrap();
}

/// Signing out is never refused, so what may be signed out one day is bounded.
#[test]
fn past_the_bound_nothing_new_enrols_and_everything_can_still_be_signed_out() {
    let mut w = Pad::standard();
    with_room(&mut w, 1, true);
    for n in 0..17u8 {
        let device = PadDevice::new(1, 100 + n, 1000 + u64::from(n), NOW);
        w.online(device.cid);
        let enrolled = w.raw(device.cid, &device.proof);
        if n == 16 {
            assert!(matches!(enrolled, Err(NodeRefusal::CapReached(_))));
            return;
        }
        enrolled.unwrap();
        let out = SignOut {
            kid: kid_of(device.sign.public_key()),
            target: Bytes(device.proof.clone()),
            proof: Bytes(device.proof.clone()),
        };
        let out = device.signed(Payload::SignOut(out), NOW, 60_000, 1);
        w.raw(device.cid, &out).unwrap();
    }
}

fn create(w: &mut Pad, who: u8, id: String) -> Result<(), NodeRefusal> {
    let fields = TaskFields {
        title: Some("t".into()),
        visibility: Some(sw_model::Visibility::Members),
        ..TaskFields::EMPTY
    };
    let write = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Create,
        task_id: id,
        fields,
    });
    w.send(who, write, 60_000).map(|_| ())
}

#[test]
fn one_person_cannot_take_all_the_tasks_nor_name_them_with_a_book() {
    let mut w = Pad::standard();
    assert_eq!(
        create(&mut w, 4, "x".repeat(129)),
        Err(NodeRefusal::Malformed)
    );
    let mut taken = 0;
    while create(&mut w, 4, format!("{taken:0128}")).is_ok() {
        taken += 1;
    }
    assert_eq!(taken, 12, "the share of one person");
    assert!(create(&mut w, 2, "another".into()).is_ok(), "control");
}
