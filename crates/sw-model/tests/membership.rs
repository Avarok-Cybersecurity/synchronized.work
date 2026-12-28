#![allow(clippy::unwrap_used, clippy::panic)] // tests fail loudly by design

//! Orders of events in which a removal must hold, and a check of every order of a longer story.

use std::collections::BTreeSet;

use sw_model::membership::{Decisions, Stand, Statement};

type D = Decisions<&'static str, &'static str>;
type S = Statement<&'static str, &'static str>;

fn set(all: &[&'static str]) -> BTreeSet<&'static str> {
    all.iter().copied().collect()
}

fn gone<'a>(all: &'a [&'static str]) -> impl Fn(&&'static str) -> bool + 'a {
    |k| all.contains(k)
}

/// `by` decides on its own copy, and hands out what it signed.
fn decide(d: &mut D, by: &'static str, ins: &[&'static str], outs: &[&'static str]) -> S {
    d.decide(&by, &set(ins), &set(outs), 1);
    d.by[by].clone()
}

fn reader(of: &[(&'static str, &S)]) -> D {
    let mut d = D::default();
    for (by, s) in of {
        d.take(*by, (*s).clone());
    }
    d
}

#[test]
fn a_device_that_missed_a_removal_cannot_undo_it() {
    let (mut desk, mut phone) = (D::default(), D::default());
    let p1 = decide(&mut phone, "phone", &["eve"], &[]);
    desk.take("phone", p1);
    let d1 = decide(&mut desk, "desk", &[], &["eve"]);
    let p2 = decide(&mut phone, "phone", &["carol"], &[]);
    let r = reader(&[("desk", &d1), ("phone", &p2)]);
    assert_eq!(r.members(&gone(&[])), set(&["carol"]));
    // Having read of it, the phone does not let her in by signing something else.
    phone.take("desk", d1.clone());
    let p3 = decide(&mut phone, "phone", &["dave"], &[]);
    let r = reader(&[("desk", &d1), ("phone", &p3)]);
    assert_eq!(r.members(&gone(&[])), set(&["carol", "dave"]));
    // Nor does it repeat that she is, for somebody who was not sent the removal.
    let r = reader(&[("phone", &p3)]);
    assert_eq!(r.members(&gone(&[])), set(&["carol", "dave"]));
    let p4 = decide(&mut phone, "phone", &["eve"], &[]);
    let r = reader(&[("desk", &d1), ("phone", &p4)]);
    assert!(r.is_in(&"eve", &gone(&[])), "control: let in again");
}

/// The desk let Bob in, the laptop took him out, and is signed out: by itself, or after a
/// thief let him in with it.
#[test]
fn a_removal_outlives_the_device_that_made_it() {
    let mut desk = D::default();
    let d1 = decide(&mut desk, "desk", &["bob"], &[]);
    let mut laptop = desk.clone();
    let l1 = decide(&mut laptop, "laptop", &[], &["bob"]);
    let l2 = decide(&mut laptop, "laptop", &["bob"], &[]);
    for last in [&l1, &l2] {
        let r = reader(&[("desk", &d1), ("laptop", last)]);
        assert!(!r.is_in(&"bob", &gone(&["laptop"])));
    }
    let r = reader(&[("desk", &d1), ("laptop", &l2)]);
    assert!(r.is_in(&"bob", &gone(&[])), "control: it was in hand");
    desk.take("laptop", l2.clone());
    let d2 = decide(&mut desk, "desk", &["bob"], &[]);
    let r = reader(&[("desk", &d2), ("laptop", &l2)]);
    assert!(r.is_in(&"bob", &gone(&["laptop"])), "the owner said so");
}

/// What a thief of `seq`'s Device can sign: `ins` let in as if every removal had been read.
fn forged(seq: u64, ins: &[&'static str], outs: &[&'static str]) -> S {
    let read = ["desk", "laptop", "phone"].map(|k| (k, u64::MAX));
    let stand = |is_in: bool| Stand {
        read: is_in.then(|| read.into()),
        out_at: if is_in { 0 } else { seq },
    };
    let ins = ins.iter().map(|p| (*p, stand(true)));
    let outs = outs.iter().map(|p| (*p, stand(false)));
    S {
        seq,
        people: ins.chain(outs).collect(),
    }
}

/// The laptop took Bob out; its thief signs something newer that does not say so. Whoever knew
/// goes on knowing, and so does whoever hears of it later.
#[test]
fn a_thief_who_rewrites_their_statement_does_not_unsay_a_removal() {
    let mut desk = D::default();
    let d1 = decide(&mut desk, "desk", &["bob"], &[]);
    let mut laptop = desk.clone();
    let l1 = decide(&mut laptop, "laptop", &[], &["bob"]);
    let clean = forged(9, &["bob"], &[]);
    let mut r = reader(&[("desk", &d1), ("laptop", &l1)]);
    assert!(!r.follows(&"laptop", &clean), "an honest node refuses it");
    assert!(r.take("laptop", clean.clone()));
    assert!(!r.is_in(&"bob", &gone(&["laptop"])));
    let mut late = reader(&[("desk", &d1), ("laptop", &clean)]);
    assert!(late.is_in(&"bob", &gone(&["laptop"])), "control");
    assert!(!late.take("laptop", l1.clone()), "it is older");
    assert_eq!(late, r, "the order does not matter");

    // The desk saw only the thief's version. Whatever it signs next, for whichever reason, it
    // did not read the removal, and does not undo it where that is known.
    desk.take("laptop", forged(20, &[], &["dummy"]));
    let d2 = decide(&mut desk, "desk", &["carol"], &["dummy"]);
    let d3 = decide(&mut desk, "desk", &["bob"], &[]);
    for d in [&d2, &d3] {
        let r = reader(&[("laptop", &l1), ("desk", d)]);
        assert!(!r.is_in(&"bob", &gone(&["laptop"])));
    }
}

/// Whatever a thief signed, however high its number, is over once the Device is signed out.
#[test]
fn a_thief_uses_nothing_up() {
    let mut desk = D::default();
    decide(&mut desk, "desk", &["bob"], &[]);
    let last = forged(u64::MAX, &["eve"], &["bob"]);
    assert!(desk.take("thief", last.clone()));
    let d2 = decide(&mut desk, "desk", &["bob"], &["eve"]);
    let r = reader(&[("thief", &last), ("desk", &d2)]);
    assert_eq!(r.members(&gone(&["thief"])), set(&["bob"]));
    let d3 = decide(&mut desk, "desk", &[], &["bob"]);
    let r = reader(&[("desk", &d3), ("thief", &last)]);
    assert_eq!(r.members(&gone(&["thief"])), set(&[]));
}

/// A Device that signs a thief out takes over whom the thief took out, not invented people.
#[test]
fn only_removals_of_people_who_were_in_are_taken_over() {
    let mut desk = D::default();
    decide(&mut desk, "desk", &["bob", "carol"], &[]);
    desk.take("thief", forged(9, &[], &["bob", "nobody"]));
    let taken = desk.removed_by(&"thief", &gone(&["thief"]));
    assert_eq!(taken, set(&["bob"]));
}

/// Two statements of one number: only what both say counts, whichever is read first.
#[test]
fn two_statements_of_the_same_number_let_in_only_whom_both_let_in() {
    let (one, two) = (
        forged(5, &["bob", "eve"], &[]),
        forged(5, &["bob"], &["carol"]),
    );
    let (r, s) = (
        reader(&[("laptop", &one), ("laptop", &two)]),
        reader(&[("laptop", &two), ("laptop", &one)]),
    );
    for d in [r, s] {
        assert_eq!(d.members(&gone(&[])), set(&["bob"]));
        assert_eq!(d.by["laptop"].people["carol"].out_at, 5);
    }
}

/// What is dropped for want of room is only the removal of people nobody else names.
#[test]
fn trimming_keeps_the_removals_that_count() {
    let mut d = D::default();
    decide(&mut d, "desk", &["bob"], &[]);
    d.take("thief", forged(5, &["eve"], &["bob", "x", "y"]));
    d.trim(&"thief", 4);
    assert_eq!(d.by["thief"].people.len(), 4, "there is room");
    d.trim(&"thief", 3);
    let kept: BTreeSet<_> = d.by["thief"].people.keys().copied().collect();
    assert_eq!(kept, set(&["bob", "eve"]));
}

/// Taken back, an admission is no removal: whom the phone lets in stays in.
#[test]
fn an_admission_taken_back_leaves_no_trace() {
    let mut desk = D::default();
    let p1 = decide(&mut D::default(), "phone", &["bob"], &[]);
    desk.take("phone", p1);
    decide(&mut desk, "desk", &["bob", "dave"], &["eve"]);
    let before = desk.by["desk"].seq;
    desk.withdraw(&"desk", &set(&["bob", "dave"]), 1);
    assert_eq!(desk.members(&gone(&[])), set(&["bob"]));
    assert!(desk.by["desk"].seq > before);
    assert_eq!(desk.by["desk"].people.len(), 1, "Eve's removal stays");
}

/// Bob is let in and taken out by three Devices in turn. Every reader who has everything
/// agrees, whatever came first; one who misses something never has more people in, unless what
/// it misses is a removal it never heard of.
#[test]
fn every_order_ends_the_same_and_no_old_message_brings_anyone_back() {
    let mut all = D::default();
    let mut said: Vec<(&'static str, S)> = Vec::new();
    let story: [(&'static str, &[&'static str], &[&'static str]); 6] = [
        ("desk", &["bob", "carol"], &[]),
        ("phone", &["bob"], &[]),
        ("laptop", &[], &["bob"]),
        ("desk", &["bob"], &[]),
        ("phone", &["bob"], &[]),
        ("laptop", &[], &["bob"]),
    ];
    for (by, ins, outs) in story {
        let s = decide(&mut all, by, ins, outs);
        said.push((by, s));
    }
    for out in [&[][..], &["laptop"], &["desk"], &["laptop", "phone"]] {
        let end = all.members(&gone(out));
        let mut order: Vec<usize> = (0..said.len()).collect();
        permute(&mut order, 0, &mut |order| {
            let mut r = D::default();
            for i in order {
                let had_last = r.by.get("laptop").is_some_and(|s| *s == said[5].1);
                r.take(said[*i].0, said[*i].1.clone());
                if had_last {
                    assert!(!r.is_in(&"bob", &gone(out)), "heard that he is out");
                }
            }
            assert_eq!(r.members(&gone(out)), end);
        });
    }
}

fn permute(all: &mut Vec<usize>, from: usize, each: &mut dyn FnMut(&[usize])) {
    if from == all.len() {
        return each(all);
    }
    for i in from..all.len() {
        all.swap(from, i);
        permute(all, from + 1, each);
        all.swap(from, i);
    }
}
