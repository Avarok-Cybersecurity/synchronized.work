#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The Citadel App becomes a Device of its person by an address, three words and a code, and
//! stops being one: its keys are written once the issuer vouched for them, and deleted after.

mod pad_support;
mod support;
mod talk_world;

use sw_app_core::talk::{In, action};
use sw_protocol::gate::SignedInFor;
use talk_world::*;

const DEVICE: &str = "talk/device";

#[test]
fn a_first_visit_says_what_signing_in_does_and_who_can_read_the_keys() {
    let mut w = TalkWorld::new();
    w.start();
    let card = w.card();
    assert_eq!(card.heading, "See your machines talk");
    assert!(card.lines[1].contains("Whoever controls this computer account can read them"));
    assert_eq!(w.talk.is_signed_in(), Some(false));
    assert!(w.kept.is_empty() && w.sent.is_empty());
}

#[test]
fn an_address_three_words_and_a_code_make_the_app_a_device_of_its_person() {
    let mut w = TalkWorld::new();
    w.start();
    w.connect();
    w.act(action::SIGN_IN, None);
    let card = w.card().clone();
    let url = card.copy.unwrap().text;
    assert!(
        url.starts_with("https://work.avarok.net/sign-in?client=synchronized.work&challenge="),
        "{url}"
    );
    assert!(url.ends_with("&return=https%3A%2F%2Fwork.avarok.net%2Fsign-in%2Fcode"));
    assert_eq!(card.words.len(), 3);
    assert!(
        w.kept.is_empty(),
        "no key is kept before the issuer vouched for it"
    );

    w.act(action::ENTER, Some(" k7qm 2xra "));
    assert_eq!(
        w.talk.is_signed_in(),
        Some(true),
        "{:?} {:?}",
        w.face,
        w.log
    );
    assert!(w.kept.contains_key(DEVICE), "{:?}", w.log);
    let app = w.view();
    assert_eq!(app.notice, None);
    assert_eq!(
        app.parties.len(),
        2,
        "both machines, and never the app itself"
    );
    assert_eq!(app.audience, "Only you see this.");
    let enrolled = SignedInFor::of_accepted_enrol(&w.sent[0]);
    assert_eq!(enrolled, Some(SignedInFor::App));
    assert!(w.log.is_empty(), "{:?}", w.log);
}

#[test]
fn a_code_that_does_not_work_says_why_and_a_spent_one_brings_a_new_address() {
    let mut w = TalkWorld::new();
    w.start();
    w.act(action::SIGN_IN, None);
    let first = w.card().copy.clone();
    w.act(action::ENTER, Some("K7QM-2XR"));
    assert_eq!(
        w.card().error.as_deref(),
        Some("A code has eight letters and digits, like K7QM-2XRA.")
    );
    w.refuse_code = Some((404, "unknown_code"));
    w.act(action::ENTER, Some(CODE));
    assert_eq!(
        w.card().error.as_deref(),
        Some("That code is not known. Compare it with the page.")
    );
    assert!(!w.card().busy);
    assert_eq!(w.card().copy, first, "the address still stands");
    w.refuse_code = Some((410, "code_expired"));
    w.act(action::ENTER, Some(CODE));
    assert_ne!(w.card().copy, first);
    assert_eq!(
        w.card().error.as_deref(),
        Some("That code has expired. Open this new address.")
    );
    w.refuse_code = None;
    w.act(action::ENTER, Some(CODE));
    assert_eq!(w.talk.is_signed_in(), Some(true));
}

#[test]
fn a_sign_in_server_with_another_key_than_before_is_sent_nothing() {
    let mut w = TalkWorld::signed_in();
    w.act(action::SIGN_OUT, None);
    w.act(action::SIGN_OUT_NOW, None);
    w.issuer = citadel_identity::ServerKey::from_seed(&[0x77; 32]);
    w.act(action::SIGN_IN, None);
    w.act(action::ENTER, Some(CODE));
    let error = w.card().error.clone().unwrap();
    assert!(error.contains("did not prove who it is"), "{error}");
    assert_eq!(w.talk.is_signed_in(), Some(false));
}

#[test]
fn an_unreachable_sign_in_server_is_said_and_the_code_can_be_tried_again() {
    let mut w = TalkWorld::new();
    w.start();
    w.act(action::SIGN_IN, None);
    let mut l = w.talk;
    let ask = l.handle(
        In::Did(
            citadel_app_sdk_types::calls::conversation::ConversationEvent::Action {
                id: action::ENTER.into(),
                text: Some(CODE.into()),
            },
        ),
        &mut w.computer,
    );
    assert!(format!("{ask:?}").contains("WellKnown"));
    let said = l.handle(In::WellKnown(Err("offline".into())), &mut w.computer);
    assert!(
        format!("{said:?}")
            .contains("No answer from work.avarok.net (offline). Try the code again."),
        "{said:?}"
    );
}

#[test]
fn opened_again_the_app_is_still_signed_in_and_enrols_no_second_time() {
    let mut w = TalkWorld::signed_in();
    w.reopen();
    assert_eq!(w.talk.is_signed_in(), Some(true));
    assert_eq!(w.view().notice.as_deref(), Some("Not connected."));
    let before = w.sent.len();
    w.connect();
    assert_eq!(w.view().notice, None);
    let new: Vec<_> = w.sent[before..]
        .iter()
        .map(|b| SignedInFor::of_accepted_enrol(b))
        .collect();
    assert_eq!(new, [None], "only the question who is there");
}

#[test]
fn a_node_that_forgot_the_app_hears_from_it_once_more() {
    let mut w = TalkWorld::signed_in();
    w.reopen();
    w.pad = {
        let mut fresh = pad_support::Pad::standard();
        fresh.enrol(M2);
        fresh
    };
    w.connect();
    w.tick(9_000);
    assert_eq!(w.view().parties.len(), 2, "known from before");
    let before = w.sent.len();
    w.tick(1_100);
    assert!(
        w.sent[before..]
            .iter()
            .any(|b| SignedInFor::of_accepted_enrol(b).is_some())
    );
    assert_eq!(w.view().notice, None);
    assert!(!w.talk.wants_frames() || w.view().notice.is_none());
}

#[test]
fn signing_out_is_confirmed_and_deletes_the_keys_and_the_notes() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (Some("claude"), "build is green"), None);
    w.send(M1, &note);
    w.tick(2_000);
    assert_eq!((w.rows.len(), w.kept.len()), (1, 3));
    w.act(action::SIGN_OUT, None);
    assert!(w.card().lines[0].contains("the 1 note"), "{:?}", w.card());
    assert!(w.card().lines[1].contains("sw-mcp device sign-out citadel-app"));
    w.act(action::STAY, None);
    assert_eq!(w.view().parties.len(), 2);
    w.act(action::SIGN_OUT, None);
    w.act(action::SIGN_OUT_NOW, None);
    assert_eq!(w.card().heading, "This app is signed out");
    assert!(w.rows.is_empty());
    let left: Vec<&String> = w.kept.keys().collect();
    assert_eq!(left, ["talk/issuer"], "the server's public key only");
    w.reopen();
    assert_eq!(w.card().heading, "See your machines talk");
}
