#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! One person's agents write without end: a colleague's list keeps room for everybody else.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::space::own_space;
use sw_node::core::{NodeCore, Rules};
use sw_protocol::payload::PadScope;
use sw_testkit::pad::issuer;

const EACH: usize = 3;
const ALL: usize = 5;

fn rules() -> Rules {
    let mut rules = support::rules(&issuer());
    rules.limits.pad_rate_per_min = 1000;
    rules.limits.pad_pending_per_writer = EACH;
    rules.limits.pad_pending_max = ALL;
    rules
}

fn world() -> Pad {
    let mut w = Pad::standard();
    let mut node = NodeCore::new(rules());
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    for cid in [101, 102, 103] {
        w.online(cid);
    }
    w
}

/// How many of `tries` notes from `who` to `to` the node takes, and why it refused the last.
fn taken(w: &mut Pad, who: u8, to: u8, tries: usize) -> (usize, Option<String>) {
    let (mut n, mut why) = (0, None);
    for _ in 0..tries {
        let note = w.note(who, &[to], PadScope::Members);
        let cid = w.dev(who).cid;
        let sent = w.raw(cid, &note).unwrap();
        let (_, stored, reason) = receipts(&sent)[0].clone();
        n += usize::from(stored);
        why = reason;
    }
    (n, why)
}

#[test]
fn one_writer_leaves_room_for_the_others() {
    let mut w = world();
    let full = Some("PendingFull".to_owned());
    assert_eq!(taken(&mut w, 1, 2, 20), (EACH, full.clone()));
    assert_eq!(taken(&mut w, 3, 2, 2), (2, None), "Carol still reaches Bob");
    assert_eq!(
        taken(&mut w, 3, 2, 1),
        (0, full),
        "the whole list has its end"
    );
    assert_eq!(taken(&mut w, 1, 3, 1), (1, None), "and Alice reaches Carol");
}

#[test]
fn ones_own_machines_share_the_whole_list() {
    let mut w = world();
    let own = own_space(&w.a.id_fp());
    w.enrol(5);
    let mut stored = 0;
    for _ in 0..20 {
        let note = w.note_in(&own, 1, &[5], PadScope::All);
        stored += usize::from(receipts(&w.raw(101, &note).unwrap())[0].1);
    }
    assert_eq!(stored, ALL, "there is nobody else to keep room for");
}
