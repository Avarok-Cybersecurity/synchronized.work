#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! One Person, several Devices: the private space that needs no invite, notes between one's
//! own machines, and signing one out. Each refusal has its control.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::space::own_space;
use sw_node::core::{NodeCore, NodeRefusal, PadRefusal};
use sw_protocol::gate::Refusal;
use sw_protocol::payload::*;
use sw_testkit::pad::issuer;

fn two_machines() -> (Pad, String) {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    w.enrol(5);
    (w, own)
}

fn restarted(w: &Pad) -> NodeCore {
    let mut node = NodeCore::new(support::rules(&issuer()));
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    node
}

#[test]
fn a_new_machine_is_announced_to_the_others_in_every_project_they_share() {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    let told = directories(&w.enrol(5));
    assert!(told.contains(&(101, own.clone(), 2)), "{told:?}");
    assert!(told.contains(&(105, own, 2)), "{told:?}");
    assert!(
        told.contains(&(102, "p".into(), 4)),
        "a co-member seals to it too: {told:?}"
    );
    assert!(
        told.iter().all(|(to, _, _)| *to != 104),
        "a stranger is told nothing"
    );
    assert!(
        directories(&w.raw(105, &w.e.enrol_at(NOW + 1000, 77)).unwrap()).is_empty(),
        "a re-enrol is no news"
    );
}

#[test]
fn a_note_to_my_machines_reaches_them_and_waits_for_each_ones_ack() {
    let (mut w, own) = two_machines();
    w.enrol(6);
    let note = w.note_in(&own, 1, &[5, 6], PadScope::All);
    let sent = w.raw(101, &note).unwrap();
    assert_eq!(reached(&sent, &note), vec![105, 106]);
    let ack = w.ack_in(&own, 5, id_of(&note));
    let sent = w.raw(105, &ack).unwrap();
    assert_eq!(
        reached(&sent, &ack),
        vec![101],
        "the writer learns which machine read it"
    );
    w.node = restarted(&w);
    assert!(
        reached(&w.online(105), &note).is_empty(),
        "acknowledged there"
    );
    assert_eq!(
        reached(&w.online(106), &note),
        vec![106],
        "still waiting on the third machine"
    );
}

#[test]
fn nobody_else_may_write_to_or_read_the_private_space() {
    let (mut w, own) = two_machines();
    let intruder = w.note_in(&own, 2, &[5], PadScope::All);
    let sent = w.raw(102, &intruder).unwrap();
    assert_eq!(
        receipts(&sent),
        vec![(102, false, Some("NotAMember".into()))]
    );
    let leak = w.note_in(&own, 1, &[5, 2], PadScope::All);
    let sent = w.raw(101, &leak).unwrap();
    assert_eq!(
        receipts(&sent),
        vec![(101, false, Some("BadRecipients".into()))]
    );
    let create = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Create,
        task_id: own.clone(),
        fields: TaskFields {
            title: Some("mine".into()),
            visibility: Some(sw_model::Visibility::Members),
            ..TaskFields::EMPTY
        },
    });
    assert_eq!(w.send(2, create, 60_000), Err(NodeRefusal::ReservedId));
    let control = w.note_in(&own, 1, &[5], PadScope::All);
    assert_eq!(reached(&w.raw(101, &control).unwrap(), &control), vec![105]);
}

#[test]
fn one_machines_ack_in_a_project_ends_the_note_on_that_persons_others() {
    let (mut w, _) = two_machines();
    let note = w.note(2, &[1, 5], PadScope::All);
    // Sealed to Alice's two machines alone, but `All` also covers Carol.
    assert!(
        !receipts(&w.raw(102, &note).unwrap())[0].1,
        "control: Carol is missing"
    );
    let note = w.note_for(2, &[1, 5], &[1]);
    let sent = w.raw(102, &note).unwrap();
    assert_eq!(reached(&sent, &note), vec![101, 105]);
    w.node.disconnected(105);
    let ack = w.ack(1, id_of(&note));
    assert_eq!(reached(&w.raw(101, &ack).unwrap(), &ack), vec![102]);
    let back = w.online(105);
    assert!(reached(&back, &note).is_empty());
    assert_eq!(
        reached(&back, &ack),
        vec![105],
        "it learns the note was dealt with"
    );
}

#[test]
fn a_signed_out_machine_gets_nothing_new_and_can_never_enrol_again() {
    let (mut w, own) = two_machines();
    let before = w.note_in(&own, 1, &[5], PadScope::All);
    assert_eq!(
        reached(&w.raw(101, &before).unwrap(), &before),
        vec![105],
        "control"
    );
    w.enrol(6);
    let bytes = w.sign_out(1, 5);
    let sent = w.raw(101, &bytes).unwrap();
    assert_eq!(
        reached(&sent, &bytes),
        vec![105, 102, 103, 101, 106],
        "every machine is told, it too, and everybody who seals to this person"
    );
    assert!(directories(&sent).contains(&(101, own.clone(), 2)));
    w.node = restarted(&w);
    for cid in [101, 105, 106] {
        assert_eq!(
            reached(&w.online(cid), &bytes),
            vec![cid],
            "and again on connect"
        );
    }
    let new = w.note_in(&own, 1, &[5, 6], PadScope::All);
    assert_eq!(
        receipts(&w.raw(101, &new).unwrap()),
        vec![(101, false, Some("BadRecipients".into()))],
        "the node will not carry anything sealed to it"
    );
    let new = w.note_in(&own, 1, &[6], PadScope::All);
    assert_eq!(reached(&w.raw(101, &new).unwrap(), &new), vec![106]);
    let from_it = w.note_in(&own, 5, &[1], PadScope::All);
    assert_eq!(
        w.raw(105, &from_it),
        Err(NodeRefusal::Gate(Refusal::UnknownKid))
    );
    let again = w.e.enrol_at(NOW + 1000, 78);
    assert_eq!(w.raw(105, &again), Err(NodeRefusal::SignedOut));
    let control = w.f.enrol_at(NOW + 1000, 79);
    assert!(
        w.raw(106, &control).is_ok(),
        "control: another machine enrols again"
    );
}

#[test]
fn only_the_same_person_signs_a_machine_out() {
    let (mut w, _) = two_machines();
    let bytes = w.sign_out(2, 5);
    let not_his = Err(NodeRefusal::Pad(PadRefusal::BadProof));
    assert_eq!(w.raw(102, &bytes), not_his);
    assert!(w.node.directory().endpoint(105).is_some());
    let own = w.sign_out(5, 5);
    assert!(
        w.raw(105, &own).is_ok(),
        "control: a machine signs itself out"
    );
    assert!(w.node.directory().endpoint(105).is_none());
}
