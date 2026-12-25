#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What an owner's Devices sign about who is in a project, at the node: who may write it, that
//! it only moves forward, that it removes people, and what stays of it when a Device is signed
//! out.

mod pad_support;
mod support;

use pad_support::*;
use sw_node::core::{NodeCore, NodeRefusal};
use sw_protocol::payload::*;
use sw_testkit::pad::{PadDevice, issuer};

/// `who` lets `ins` in, having read the removals `read`, and takes `outs` out.
fn say(w: &mut Pad, who: u8, read: &[(u8, u64)], seq: u64, ins: &[u8], outs: &[u8]) -> Vec<u8> {
    let list = w.members("p", who, read, seq, ins, outs);
    w.signed(who, Payload::Members(list), 60_000)
}

fn sign_out(w: &mut Pad, by: u8, who: u8) {
    let out = w.sign_out(by, who);
    w.raw(w.dev(by).cid, &out).unwrap();
}

fn has(sent: &[(u64, Vec<u8>)]) -> bool {
    directories(sent).iter().any(|(_, p, _)| p == "p")
}

fn restart(w: &mut Pad) {
    let mut node = NodeCore::new(support::rules(&issuer()));
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
}

#[test]
fn a_list_reaches_every_member_and_is_sent_again_on_connect() {
    let mut w = Pad::standard();
    let bytes = say(&mut w, 1, &[], 1, &[2, 3], &[]);
    let sent = w.raw(101, &bytes).unwrap();
    let mut to = reached(&sent, &bytes);
    to.sort();
    assert_eq!(to, vec![101, 102, 103]);
    restart(&mut w);
    let sent = w.online(103);
    assert_eq!(reached(&sent, &bytes), vec![103]);
    let list_at = sent.iter().position(|(_, b)| *b == bytes).unwrap();
    let directory = directories(&sent[..list_at]);
    assert!(directory.iter().all(|(_, p, _)| p != "p"), "the list first");
    // Asked again, it answers its sender alone.
    let again = say(&mut w, 1, &[], 1, &[2, 3], &[]);
    w.online(101);
    assert_eq!(reached(&w.raw(101, &again).unwrap(), &bytes), vec![101]);
}

#[test]
fn a_list_only_moves_forward_and_only_the_owner_writes_one() {
    let mut w = Pad::standard();
    let forged = say(&mut w, 2, &[], 9, &[2, 4], &[]);
    assert!(w.raw(102, &forged).is_err(), "a member is not the owner");
    let new = say(&mut w, 1, &[], 2, &[2], &[3]);
    w.raw(101, &new).unwrap();
    let older = say(&mut w, 1, &[], 1, &[2, 3], &[]);
    let unsaid = say(&mut w, 1, &[], 3, &[2, 3], &[]);
    for refused in [older, unsaid] {
        assert_eq!(w.raw(101, &refused), Err(NodeRefusal::StaleVersion));
    }
}

#[test]
fn a_removed_member_gets_and_sends_nothing_more() {
    let mut w = Pad::standard();
    let both = say(&mut w, 1, &[], 1, &[2, 3], &[]);
    w.raw(101, &both).unwrap();
    let note = w.note(3, &[1, 2], PadScope::All);
    assert!(receipts(&w.raw(103, &note).unwrap())[0].1, "control");
    let without = say(&mut w, 1, &[], 2, &[2], &[3]);
    w.raw(101, &without).unwrap();
    let from = w.note(3, &[1], PadScope::All);
    let refused = receipts(&w.raw(103, &from).unwrap());
    assert_eq!(refused, vec![(103, false, Some("NotAMember".into()))]);
    let to = w.note(1, &[2, 3], PadScope::All);
    let refused = receipts(&w.raw(101, &to).unwrap());
    assert_eq!(refused, vec![(101, false, Some("BadRecipients".into()))]);
    assert!(directories(&w.online(103)).iter().all(|(_, p, _)| p != "p"));
}

/// A stolen Device of the owner says the last word there is, then is signed out.
#[test]
fn a_thiefs_last_word_goes_with_the_thief() {
    let mut w = Pad::standard();
    w.enrol(5);
    let last = say(&mut w, 5, &[(1, u64::MAX)], u64::MAX, &[3], &[2]);
    w.raw(105, &last).unwrap();
    sign_out(&mut w, 1, 5);
    let hers = say(&mut w, 1, &[(5, u64::MAX)], 1, &[2], &[]);
    w.raw(101, &hers).unwrap();
    for restarted in [false, true] {
        if restarted {
            restart(&mut w);
        }
        assert!(has(&w.online(102)), "Bob is in again");
        assert!(!has(&w.online(103)), "Carol is out");
    }
}

/// Her desk let Carol in, her laptop took her out, and the laptop is retired. Nobody signs
/// anything more, and the node starts again.
#[test]
fn a_removal_outlives_the_machine_that_made_it() {
    let mut w = Pad::standard();
    w.enrol(5);
    let desk = say(&mut w, 1, &[], 1, &[2, 3], &[]);
    w.raw(101, &desk).unwrap();
    assert!(has(&w.online(103)), "control");
    let laptop = say(&mut w, 5, &[(1, 1)], 1, &[], &[3]);
    w.raw(105, &laptop).unwrap();
    sign_out(&mut w, 1, 5);
    for restarted in [false, true] {
        if restarted {
            restart(&mut w);
        }
        assert!(!has(&w.online(103)), "Carol stays out");
        let sent = w.online(102);
        assert!(has(&sent), "Bob is in");
        assert_eq!(reached(&sent, &laptop), vec![102], "and is shown why");
    }
}

/// The laptop alone kept the list, Carol not on it.
#[test]
fn retiring_the_only_machine_that_signed_does_not_open_the_project_again() {
    let mut w = Pad::standard();
    w.enrol(5);
    let laptop = say(&mut w, 5, &[], 1, &[2], &[3]);
    w.raw(105, &laptop).unwrap();
    sign_out(&mut w, 1, 5);
    restart(&mut w);
    assert!(!has(&w.online(102)) && !has(&w.online(103)));
}

/// Laptop signed out by the desk, the desk by the third machine: who was away hears of both.
#[test]
fn a_sign_out_is_sent_before_that_of_the_machine_that_ordered_it() {
    for (first, second) in [(5, 6), (6, 5)] {
        let mut w = Pad::standard();
        w.enrol(5);
        w.enrol(6);
        let laptop = w.sign_out(second, first);
        w.raw(w.dev(second).cid, &laptop).unwrap();
        let desk = w.sign_out(1, second);
        w.raw(101, &desk).unwrap();
        restart(&mut w);
        let sent = w.online(102);
        let at = |bytes: &[u8]| sent.iter().position(|(_, b)| b == bytes).unwrap();
        assert!(at(&laptop) < at(&desk));
        // Ordered again by a machine that is still there, it takes the place of the first.
        let again = w.sign_out(1, first);
        w.online(101);
        w.raw(101, &again).unwrap();
        assert_eq!(reached(&w.online(102), &again), vec![102]);
        assert_eq!(reached(&w.online(102), &laptop), Vec::<u64>::new());
    }
}

/// Carol joins, and a new machine of Alice's enrols, while everybody is connected. Each hears of
/// the sign-outs that concern them before anything those machines had signed.
#[test]
fn who_comes_later_hears_of_a_sign_out_before_the_lists_it_undoes() {
    let mut w = Pad::standard();
    w.enrol(5);
    let laptop = say(&mut w, 5, &[], 1, &[2, 3], &[]);
    w.raw(105, &laptop).unwrap();
    let hers = say(&mut w, 1, &[], 1, &[2], &[]);
    w.raw(101, &hers).unwrap();
    let out = w.sign_out(1, 5);
    w.raw(101, &out).unwrap();
    let before = |sent: &[(u64, Vec<u8>)], to: u64| {
        let theirs: Vec<&Vec<u8>> = sent
            .iter()
            .filter(|(c, _)| *c == to)
            .map(|s| &s.1)
            .collect();
        let at = |bytes: &[u8]| theirs.iter().position(|b| *b == bytes);
        assert!(at(&out).is_some(), "told");
        assert!(at(&laptop).is_none_or(|l| at(&out) < Some(l)), "in time");
    };
    let let_in = say(&mut w, 1, &[], 2, &[2, 3], &[]);
    before(&w.raw(101, &let_in).unwrap(), 103);
    let sent = w.enrol(6);
    before(&sent, w.dev(6).cid);
}

/// Members check the owner's signature, so the node lets nobody hand a project on.
#[test]
fn a_stolen_device_cannot_give_the_project_away() {
    let mut w = Pad::standard();
    let fields = TaskFields {
        owner: Some(w.dev(3).id_fp()),
        ..TaskFields::EMPTY
    };
    let give = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Update,
        task_id: "p".into(),
        fields,
    });
    assert!(w.send(1, give, 60_000).is_err());
    let delete = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Delete,
        task_id: "p".into(),
        fields: TaskFields::EMPTY,
    });
    assert!(w.send(1, delete, 60_000).is_err(), "nor make room for it");
    let hers = say(&mut w, 1, &[], 1, &[2], &[]);
    assert!(w.raw(101, &hers).is_ok(), "she goes on");
}

#[test]
fn a_list_costs_about_what_it_weighs() {
    let mut w = Pad::standard();
    let mut sessions = 3;
    for person in 1..=3u8 {
        for i in 0..15u8 {
            let seed = person * 40 + i;
            let cid = 1000 + u64::from(seed);
            let d = PadDevice::new(person, seed, cid, NOW);
            w.online(cid);
            w.raw(cid, &d.proof).unwrap();
            sessions += 1;
        }
    }
    let mut refused = 0;
    for n in 0..12 {
        let bytes = say(&mut w, 1, &[], n + 1, &[2, 3], &[]);
        match w.raw(101, &bytes) {
            Ok(sent) => {
                let out: usize = sent.iter().map(|(_, b)| b.len()).sum();
                assert!(out < (sessions + 2) * bytes.len(), "{out} B");
            }
            Err(e) => {
                assert_eq!(e, NodeRefusal::RateLimited);
                refused += 1;
            }
        }
    }
    assert!((1..12).contains(&refused), "and only so many a minute");
}
