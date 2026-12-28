#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a person writes in the Citadel App: sealed to the machines they chose, kept by this
//! node's core, and acknowledged by the machines' agents.

mod pad_support;
mod support;
mod talk_world;

use citadel_app_sdk_types::calls::conversation::{ConversationAck, ConversationComposer};
use pad_support::*;
use sw_protocol::pad::{Place, open_text};
use sw_protocol::payload::Payload;
use talk_world::written::body_of;
use talk_world::*;

/// The last note this app sent, as the machine `who` reads it.
fn read_by(w: &TalkWorld, who: u8) -> Option<String> {
    let note = w.sent.last().unwrap();
    let body = body_of(note);
    let Payload::PadNote(n) = body.payload else {
        panic!("a note")
    };
    let device = w.pad.dev(who);
    let text = open_text(&n.body, device.cid, &device.kem).ok()?;
    let app = sw_crypto::kid_of(&w.app().sign_pk);
    let place = Place {
        project: &w.own,
        writer: &app,
        about: None,
    };
    Some(text.unbound(place).expect("bound to its place").body)
}

#[test]
fn a_note_to_one_machine_is_taken_when_the_node_has_it_and_shows_who_answers() {
    let mut w = TalkWorld::signed_in();
    assert_eq!(
        w.view().composer,
        ConversationComposer::On { max_bytes: 4096 }
    );
    let at_ms = w.computer.now.ms;
    w.write(1, &[M2], " please rebase \n");
    assert_eq!(w.answers, [(1, None)]);
    assert_eq!(read_by(&w, M2).as_deref(), Some("please rebase"));
    assert_eq!(read_by(&w, M1), None);

    let note = w.sent.last().unwrap().clone();
    let two = w.name(M2);
    let row = w.row(&note).clone();
    assert_eq!((row.sender.as_str(), row.own), ("You", true));
    assert_eq!((row.text.as_str(), row.at_ms), ("please rebase", at_ms));
    assert_eq!(row.to_label.as_deref(), Some(two.as_str()));
    assert_eq!(row.waiting, Some(format!("Waiting for {two}")));

    w.answer(M2, &note, (Some("codex"), "done"), true);
    assert!(w.log.is_empty(), "{:?}", w.log);
    let row = w.row(&note);
    let ack = ConversationAck {
        by: format!("codex on {two}"),
        at_ms: NOW,
        text: Some("done".into()),
    };
    assert_eq!(
        (row.waiting.as_ref(), row.acks.as_slice()),
        (None, &[ack][..])
    );

    w.tick(2000);
    w.reopen();
    w.connect();
    assert_eq!(w.row(&note).sender, "You", "kept with the others");
    assert!(w.log.is_empty(), "{:?}", w.log);
}

#[test]
fn a_note_to_several_is_one_note_that_each_can_read() {
    let mut w = TalkWorld::signed_in();
    let before = w.sent.len();
    w.write(7, &[M1, M2], "stop the benchmarks");
    assert_eq!(
        (w.answers.as_slice(), w.sent.len()),
        (&[(7, None)][..], before + 1)
    );
    for who in [M1, M2] {
        assert_eq!(read_by(&w, who).as_deref(), Some("stop the benchmarks"));
    }
    let row = w.row(w.sent.last().unwrap());
    assert_eq!(row.to_label.as_deref(), Some("every machine"));
}

#[test]
fn a_note_that_cannot_go_is_refused_and_nothing_is_sent() {
    let mut w = TalkWorld::signed_in();
    let before = w.sent.len();
    let refused = |w: &mut TalkWorld, to: &[u8], text: &str| {
        w.write(1, to, text);
        w.answers.pop().unwrap().1.expect("refused")
    };
    assert_eq!(refused(&mut w, &[M2], " \n "), "There is nothing to send.");
    let long = refused(&mut w, &[M2], &"é".repeat(2049));
    assert_eq!(long, "A note holds 4096 bytes, and this has 4098.");
    assert_eq!(refused(&mut w, &[], "hi"), "Choose at least one machine.");
    w.disconnect();
    assert_eq!(
        refused(&mut w, &[M2], "hi"),
        "Not connected. It was not sent."
    );
    let ConversationComposer::Off { why } = &w.view().composer else {
        panic!("nothing can be sent while not connected")
    };
    assert_eq!(why, "Not connected");
    assert_eq!((w.sent.len(), w.rows.len()), (before, 0));
}

#[test]
fn a_machine_that_signed_out_gets_no_more_notes() {
    let mut w = TalkWorld::signed_in();
    w.sign_machine_out(M1, M2);
    let two = w.name(M2);
    w.write(1, &[M2], "are you there");
    assert_eq!(w.answers, [(1, Some(format!("{two} is signed out.")))]);
}

#[test]
fn without_an_answer_it_may_have_been_sent_and_a_late_one_shows_it() {
    let mut w = TalkWorld::signed_in();
    w.deaf = true;
    w.write(1, &[M2], "deploy it");
    let note = w.sent.last().unwrap().clone();
    assert!(w.answers.is_empty() && w.rows.is_empty());
    assert!(w.talk.wants_frames(), "it waits for the node");
    w.tick(9_000);
    assert!(w.answers.is_empty());
    w.tick(1_000);
    let said = "synchronized.work did not answer. It may have been sent: look for it here before you send it again.";
    assert_eq!(w.answers, [(1, Some(said.into()))]);
    let sent = w.pad.raw(APP_CID, &note).unwrap();
    w.deliver(sent);
    assert_eq!(w.row(&note).text, "deploy it");
    assert_eq!(w.answers.len(), 1);

    w.write(2, &[M2], "and this");
    w.disconnect();
    assert_eq!(
        w.answers[1],
        (
            2,
            Some(said.replace(
                "synchronized.work did not answer.",
                "The connection dropped."
            ))
        )
    );
}

#[test]
fn a_refusal_of_the_node_is_said_in_words_and_leaves_no_row() {
    let mut w = TalkWorld::signed_in();
    for send in 0..200 {
        w.write(send, &[M2], "again");
        if let Some((_, Some(why))) = w.answers.last() {
            assert!(why.starts_with("Too many") && why.ends_with('.'), "{why}");
            assert_eq!(w.rows.len(), send as usize);
            return;
        }
    }
    panic!("the node limits how much one device writes");
}
