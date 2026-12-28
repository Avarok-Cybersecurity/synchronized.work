#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a person reads in the Citadel App: the notes their agents write to each other from two
//! machines, relayed by this node's core, and who acknowledged which.

mod pad_support;
mod support;
mod talk_world;

use citadel_app_sdk_types::calls::conversation::ConversationAck;
use pad_support::*;
use sw_protocol::payload::Payload;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use talk_world::written::body_of;
use talk_world::*;

/// The same sealed text under another Device's name and signature.
fn resigned(w: &mut TalkWorld, note: &[u8], who: u8) -> Vec<u8> {
    let Payload::PadNote(mut n) = body_of(note).payload else {
        panic!("a note")
    };
    n.proof = Bytes(w.pad.dev(who).proof.clone());
    w.pad.signed(who, Payload::PadNote(n), HOUR)
}

/// The same note, written `later_ms` later.
fn dated(w: &TalkWorld, note: &[u8], later_ms: u64) -> Vec<u8> {
    let mut body = body_of(note);
    body.iat += later_ms;
    let signed = SwMessage::signed(&body, &w.pad.dev(M1).sign).unwrap();
    signed.to_bytes().unwrap()
}

#[test]
fn a_note_between_two_machines_is_a_row_until_it_is_acknowledged_and_after() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (Some("claude"), "build is green"), None);
    w.send(M1, &note);
    let (one, two) = (w.name(M1), w.name(M2));
    let row = w.row(&note).clone();
    assert_eq!(row.sender, format!("{one} · calls itself claude"));
    assert_eq!(row.to_label.as_deref(), Some(two.as_str()));
    assert_eq!((row.text.as_str(), row.own), ("build is green", false));
    assert_eq!(row.at_ms, NOW);
    assert_eq!(row.waiting, Some(format!("Waiting for {two}")));

    w.answer(M2, &note, (Some("codex"), "taking it"), true);
    let row = w.row(&note);
    assert_eq!(row.waiting, None);
    let ack = ConversationAck {
        by: format!("codex on {two}"),
        at_ms: NOW,
        text: Some("taking it".into()),
    };
    assert_eq!(row.acks, [ack]);
    let party = &w.view().parties;
    let machine = party.iter().find(|p| p.name == two).unwrap();
    assert_eq!(machine.lines, ["codex"]);
    assert!(machine.state.text == "last heard" && machine.state.at_ms.is_some());
    assert!(w.log.is_empty(), "{:?}", w.log);
}

#[test]
fn a_note_to_one_agent_names_the_agent() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "review this"), Some((M2, "codex")));
    w.send(M1, &note);
    let row = w.row(&note);
    assert_eq!(row.to_label, Some(format!("codex on {}", w.name(M2))));
    assert_eq!(row.sender, w.name(M1));
}

#[test]
fn an_answer_without_a_copy_for_the_app_says_so() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "is it done?"), None);
    w.send(M1, &note);
    w.answer(M2, &note, (None, "yes"), false);
    let acks = &w.row(&note).acks;
    assert_eq!(
        acks[0].by,
        format!("{}, with an answer this app got no copy of", w.name(M2))
    );
    assert_eq!(acks[0].text, None);
}

#[test]
fn a_note_nobody_took_in_time_is_no_longer_waited_for() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "anyone?"), None);
    w.send(M1, &note);
    w.computer.now.ms += HOUR + 1;
    w.reopen();
    assert_eq!(
        w.row(&note).waiting,
        Some(format!(
            "Not acknowledged by {}, and no longer open",
            w.name(M2)
        ))
    );
}

#[test]
fn what_was_read_is_there_without_a_connection_and_not_twice_with_one() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (Some("claude"), "kept"), None);
    w.send(M1, &note);
    w.disconnect();
    let notice = w.view().notice.clone().unwrap();
    assert_eq!(notice.text, "Not connected. Last updated");
    assert!(notice.at_ms.is_some());
    w.reopen();
    assert_eq!(w.row(&note).text, "kept");
    w.connect();
    assert_eq!(w.rows.len(), 1);
    assert_eq!(w.view().notice, None);
    assert!(w.log.is_empty(), "{:?}", w.log);
}

#[test]
fn a_note_altered_on_its_way_and_one_of_another_person_are_not_shown() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "true"), None);
    let mut altered = note.clone();
    let last = altered.len() - 1;
    altered[last] ^= 1;
    w.deliver(vec![(APP_CID, altered)]);
    assert!(w.rows.is_empty());
    assert_eq!(w.log.len(), 1);

    // Bob's own key and proof, in Alice's space.
    let alices = w.note(M1, &[M2], (None, "from bob"), None);
    let bobs = resigned(&mut w, &alices, 2);
    w.deliver(vec![(APP_CID, bobs)]);
    assert!(w.rows.is_empty());
    assert!(w.log[1].contains("another person"), "{:?}", w.log);
}

#[test]
fn a_text_one_machine_copied_from_another_is_refused() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "mine"), None);
    let copy = resigned(&mut w, &note, M2);
    w.deliver(vec![(APP_CID, copy)]);
    assert!(w.rows.is_empty());
    assert!(w.log[0].contains("written by somebody else"), "{:?}", w.log);
}

#[test]
fn a_machine_that_signed_out_keeps_its_name_and_owes_nothing() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "one last thing"), None);
    w.send(M1, &note);
    let out = w.pad.sign_out(M1, M2);
    w.send(M1, &out);
    let two = w.name(M2);
    let row = w.row(&note);
    assert_eq!(
        (row.to_label.as_deref(), row.waiting.as_deref()),
        (Some(two.as_str()), None)
    );
    let party = w.view().parties.iter().find(|p| p.name == two).cloned();
    let party = party.expect("a machine that signed out stays listed");
    assert!(party.state.text == "signed out" && !party.writable);
}

#[test]
fn a_machine_signing_the_app_out_deletes_its_keys_and_says_who_did() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, "secret"), None);
    w.send(M1, &note);
    let out = w.sign_app_out(M1);
    w.send(M1, &out);
    assert_eq!(w.card().heading, "This app was signed out");
    assert_eq!(w.card().lines[0], format!("{} signed it out.", w.name(M1)));
    assert!(w.rows.is_empty());
    let left: Vec<&String> = w.kept.keys().collect();
    assert_eq!(left, ["talk/issuer"]);
}

#[test]
fn many_notes_keep_the_newest_in_the_page_and_on_the_computer() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (None, &"x".repeat(3000)), None);
    for n in 0..320 {
        let later = dated(&w, &note, n);
        w.deliver(vec![(APP_CID, later)]);
    }
    assert_eq!(w.rows.len(), 300);
    assert!(!w.rows.contains_key(&hex(&id_of(&note))));
    w.close();
    assert!(w.kept["talk/notes"].len() <= 200 * 1024);
    w.reopen();
    assert!((40..300).contains(&w.rows.len()), "{}", w.rows.len());
    assert!(w.rows.values().any(|r| r.at_ms == NOW + 319));
}
