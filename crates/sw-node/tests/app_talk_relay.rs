#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The app's code reaches the issuer through a host in between. Whatever that host does with the
//! request or the answer, the app becomes a Device by the issuer's word for its own key or not at
//! all; and what the person is told says who did not answer and what to do.

mod pad_support;
mod support;
mod talk_world;

use serde_json::json;
use sw_app_core::talk::{In, action};
use talk_world::*;

/// Alice, with an address open.
fn approving() -> TalkWorld {
    let mut w = TalkWorld::new();
    w.start();
    w.act(action::SIGN_IN, None);
    w
}

fn entered(mut w: TalkWorld) -> (TalkWorld, String) {
    w.act(action::ENTER, Some(CODE));
    assert_eq!(w.talk.is_signed_in(), Some(false));
    assert!(w.kept.is_empty() && !w.card().busy);
    let error = w.card().error.clone().unwrap();
    (w, error)
}

#[test]
fn a_host_that_names_its_own_device_gets_no_assertion() {
    let mut w = approving();
    w.on_the_way = Some(|r| r["device"] = json!("citadel-app#AAAA"));
    let (mut w, error) = entered(w);
    assert!(error.contains("belongs to another address"), "{error}");
    assert!(w.answered.is_empty(), "the issuer signed nothing");
    w.on_the_way = None;
    w.act(action::ENTER, Some(CODE));
    assert_eq!(w.talk.is_signed_in(), Some(true), "{:?}", w.face);
}

#[test]
fn a_host_that_asks_by_version_1_gets_no_assertion() {
    for own in [false, true] {
        let mut w = approving();
        w.on_the_way = Some(if own {
            |r| (r["v"], r["device"]) = (json!(1), json!("citadel-app#AAAA"))
        } else {
            |r| r["v"] = json!(1)
        });
        let (w, _) = entered(w);
        assert!(w.answered.is_empty(), "the issuer signed nothing");
    }
}

#[test]
fn an_answer_to_an_earlier_sign_in_is_not_taken_for_this_one() {
    let mut w = TalkWorld::signed_in();
    w.act(action::SIGN_OUT, None);
    w.act(action::SIGN_OUT_NOW, None);
    w.act(action::SIGN_IN, None);
    w.instead = Some(w.answered.clone());
    let (_, error) = entered(w);
    assert_eq!(
        error,
        "The answer was not for this app, so nothing was kept. Choose Start again."
    );
}

#[test]
fn an_answer_to_somebody_elses_sign_in_is_not_taken() {
    let other = {
        let mut w = TalkWorld::new();
        // Another app's keys: this computer's randomness is one draw further on.
        w.start();
        w.act(action::SIGN_IN, None);
        w.act(action::SIGN_IN, None);
        w.act(action::ENTER, Some(CODE));
        w.answered
    };
    let mut w = approving();
    w.instead = Some(other);
    let (_, error) = entered(w);
    assert!(error.contains("not for this app"), "{error}");
}

#[test]
fn an_answer_signed_with_another_key_says_the_app_needs_an_update() {
    let mut w = approving();
    w.issuer = citadel_identity::ServerKey::from_seed(&[0x77; 32]);
    let (_, error) = entered(w);
    assert!(error.contains("the key of work.avarok.net"), "{error}");
    assert!(error.contains("Update the app"), "{error}");
}

#[test]
fn an_address_after_start_again_has_another_challenge() {
    let mut w = approving();
    let first = w.card().clone();
    w.act(action::SIGN_IN, None);
    assert_ne!(
        (&w.card().copy, &w.card().words),
        (&first.copy, &first.words)
    );
}

#[test]
fn a_failure_names_who_did_not_answer_and_what_to_do() {
    for (answer, said) in [
        (
            Err("policy: denied".to_owned()),
            "synchronized.work did not answer. Check that this computer is online, then try the code again.",
        ),
        (
            Ok((502, "issuer_no_answer")),
            "work.avarok.net did not answer synchronized.work. Wait a minute, then try the code again.",
        ),
        (
            Ok((429, "too_many")),
            "Too many tries. Wait a minute, then try the code again.",
        ),
        // A service without the route, and an issuer that does not know version 2.
        (
            Ok((404, "")),
            "synchronized.work cannot sign in this version of the app. Update the app if you are offered to, or try again later.",
        ),
        (
            Ok((400, "malformed_request")),
            "synchronized.work cannot sign in this version of the app. Update the app if you are offered to, or try again later.",
        ),
        (
            Ok((500, "")),
            "synchronized.work could not check the code now. Wait a minute, then try it again.",
        ),
    ] {
        let mut w = approving();
        let refused = |(status, code): (u16, &str)| (status, json!({ "error": code }).to_string());
        w.feed(In::Completed(
            answer
                .map(refused)
                .map(|(status, body)| (status, body.into_bytes())),
        ));
        assert_eq!(w.card().error.as_deref(), Some(said));
        assert_eq!(w.log.len(), 1, "the host's log has the reason: {:?}", w.log);
    }
}
