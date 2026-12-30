#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The app reads along: it is sent the notes and acks of its Person's own machines, nothing
//! waits for it, and an ack's reply may be sealed to it beside the note's writer.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::space::own_space;
use sw_node::core::{NodeCore, Rules};
use sw_protocol::payload::PadScope;
use sw_testkit::pad::issuer;

fn rules() -> Rules {
    let mut rules = support::rules(&issuer());
    rules.limits.pad_pending_max = 2;
    rules.limits.pad_rate_per_min = 100;
    rules
}

/// Alice's three machines and her app; notes of the app's Person fill at two.
fn world() -> (Pad, String) {
    let mut w = Pad::standard();
    let mut node = NodeCore::new(rules());
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    for cid in [101, 102, 103] {
        w.online(cid);
    }
    let own = own_space(&w.a.id_fp());
    w.enrol(5);
    w.enrol(6);
    w.enrol(APP);
    (w, own)
}

fn refusal(sent: &[(u64, Vec<u8>)]) -> Option<String> {
    receipts(sent).into_iter().find_map(|(_, _, why)| why)
}

#[test]
fn notes_the_app_has_not_answered_never_count_as_waiting() {
    let (mut w, own) = world();
    for _ in 0..5 {
        let note = w.note_in(&own, 1, &[APP], PadScope::All);
        assert_eq!(refusal(&w.raw(101, &note).unwrap()), None);
    }
    for _ in 0..5 {
        let note = w.note_for(2, &[APP], &[1]);
        assert_eq!(refusal(&w.raw(102, &note).unwrap()), None, "in a project");
    }
    for _ in 0..5 {
        let note = w.note_in(&own, 1, &[5, APP], PadScope::All);
        let id = id_of(&note);
        assert_eq!(refusal(&w.raw(101, &note).unwrap()), None);
        let ack = w.ack_in(&own, 5, id);
        w.raw(105, &ack).unwrap();
    }
    for expected in [None, None, Some("PendingFull".to_owned())] {
        let note = w.note_in(&own, 1, &[5, APP], PadScope::All);
        let sent = w.raw(101, &note).unwrap();
        assert_eq!(refusal(&sent), expected, "control: a machine's do");
    }
}

#[test]
fn an_app_is_sent_every_kept_note_and_ack_when_it_connects() {
    let (mut w, own) = world();
    w.node.disconnected(APP_CID);
    let note = w.note_in(&own, 1, &[5, APP], PadScope::All);
    w.raw(101, &note).unwrap();
    let ack = w.reply_in(&own, 5, id_of(&note), &[1, APP]);
    assert_eq!(reached(&w.raw(105, &ack).unwrap(), &ack), vec![101]);
    let unseen = w.note_in(&own, 1, &[5], PadScope::All);
    w.raw(101, &unseen).unwrap();
    for _ in 0..2 {
        let sent = w.online(APP_CID);
        assert_eq!(reached(&sent, &note), vec![APP_CID]);
        assert_eq!(reached(&sent, &ack), vec![APP_CID]);
        assert!(reached(&sent, &unseen).is_empty(), "not sealed to it");
    }
    w.node.disconnected(APP_CID);
    let theirs = w.note_for(2, &[1, APP], &[1]);
    w.raw(102, &theirs).unwrap();
    let settled = w.ack(1, id_of(&theirs));
    w.raw(101, &settled).unwrap();
    let sent = w.online(APP_CID);
    assert_eq!(reached(&sent, &theirs), vec![APP_CID], "a project's too");
    assert_eq!(reached(&sent, &settled), vec![APP_CID]);
    let machine = w.online(105);
    assert!(reached(&machine, &note).is_empty(), "control: it answered");
}

#[test]
fn a_reply_may_go_to_the_ackers_own_app_too_and_to_nobody_else() {
    let (mut w, own) = world();
    let cases: [(&[u8], bool); 5] = [
        (&[1, APP], true),
        (&[1], true),
        (&[APP], false),
        (&[1, 6], false),
        (&[1, 2], false),
    ];
    for (to, taken) in cases {
        let note = w.note_in(&own, 1, &[5, APP], PadScope::All);
        w.raw(101, &note).unwrap();
        let ack = w.reply_in(&own, 5, id_of(&note), to);
        let sent = w.raw(105, &ack).unwrap();
        let why = refusal(&sent);
        assert_eq!(why.is_none(), taken, "{to:?}: {why:?}");
        let mut got = reached(&sent, &ack);
        got.sort_unstable();
        let both = vec![101, APP_CID];
        assert_eq!(got, if taken { both } else { vec![] }, "{to:?}");
        if !taken {
            assert_eq!(why.as_deref(), Some("BadRecipients"));
            let plain = w.ack_in(&own, 5, id_of(&note));
            w.raw(105, &plain).unwrap();
        }
    }
    let theirs = w.note_for(2, &[1], &[1]);
    w.raw(102, &theirs).unwrap();
    let ack = w.reply_in("p", 1, id_of(&theirs), &[2, APP]);
    let sent = w.raw(101, &ack).unwrap();
    assert_eq!(
        refusal(&sent).as_deref(),
        Some("BadRecipients"),
        "a project"
    );
}

#[test]
fn a_note_between_two_agents_of_one_machine_reaches_the_app_with_its_answer() {
    let (mut w, own) = world();
    let note = w.note_in(&own, 1, &[APP], PadScope::All);
    assert_eq!(reached(&w.raw(101, &note).unwrap(), &note), vec![APP_CID]);
    let ack = w.reply_in(&own, 1, id_of(&note), &[APP]);
    let sent = w.raw(101, &ack).unwrap();
    assert_eq!(
        (refusal(&sent), reached(&sent, &ack)),
        (None, vec![APP_CID])
    );
    assert!(
        reached(&w.online(101), &ack).is_empty(),
        "it wrote it itself"
    );
    let other = w.ack_in(&own, 5, id_of(&note));
    let sent = w.raw(105, &other).unwrap();
    assert_eq!(refusal(&sent).as_deref(), Some("NotATarget"), "control");
}
