#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a person sees before any machine of theirs is there: what signing in will ask for, and
//! then the line to run, without asking for it.

mod pad_support;
mod support;
mod talk_world;

use citadel_app_sdk_types::calls::conversation::{
    ConversationFace, ConversationStatusKind as Kind,
};
use sw_app_core::talk::{LATE_MS, LINE, action, fingerprint};
use talk_world::dressed::*;
use talk_world::*;

#[test]
fn with_no_machine_signed_in_the_line_is_there_without_asking() {
    let mut w = dressed_and_signed_in();
    assert!(matches!(w.face, Some(ConversationFace::View(_))));
    for (by, who) in [(M1, M2), (M1, M1)] {
        let out = w.pad.sign_out(by, who);
        w.send(by, &out);
    }
    let look = w.look.clone().unwrap();
    assert_eq!(
        (look.title.as_str(), look.subtitle.as_str()),
        ("Your bots", "No bots yet")
    );
    assert_eq!(look.section.as_deref(), Some(action::BOTS));
    assert_eq!(w.card().heading, "Add your first machine");
    assert!(
        w.card().actions.is_empty(),
        "copying the line is the thing to do"
    );
    let steps = w.card().guide.as_ref().unwrap().steps.clone();
    assert_eq!(steps[0].copy.as_ref().unwrap().text, LINE);
    assert_eq!(
        steps
            .iter()
            .filter(|s| s.copy.as_ref().is_some_and(|c| c.text == LINE))
            .count(),
        1
    );
    // Unasked, it never tells a person off for not having run anything.
    w.tick(LATE_MS + 1000);
    let (kind, text) = status(&w);
    assert_eq!(kind, Kind::Waiting);
    assert!(
        text.starts_with("Waiting for your first machine."),
        "{text}"
    );
    assert!(!w.talk.wants_frames(), "nothing shown changes with time");

    // Looked away from, it is not pushed back in front of the person.
    w.act(action::NOTES, None);
    assert_eq!(w.look.as_ref().unwrap().title, "Conversation");
    assert!(matches!(w.face, Some(ConversationFace::View(_))));
    w.act(action::BOTS, None);
    assert_eq!(w.card().heading, "Add your first machine");

    let sent = w.pad.enrol(M3);
    w.deliver(sent);
    let (kind, text) = status(&w);
    assert_eq!(kind, Kind::Done);
    assert!(
        text.starts_with(&format!("{} is here.", w.name(M3))),
        "{text}"
    );
    assert_eq!(w.card().words, fingerprint(&kid(&w, M3)));
    assert_eq!(w.card().actions[0].id, action::NOTES);
}

#[test]
fn a_first_visit_says_what_signing_in_will_ask_for() {
    let mut w = dressed();
    w.start();
    assert_eq!(w.card().heading, "See your bots work together");
    let steps = w.card().guide.as_ref().unwrap().steps.clone();
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|s| s.copy.is_none()));
    assert!(w.card().guide.as_ref().unwrap().status.is_none());

    let mut plain = TalkWorld::new();
    plain.start();
    assert!(plain.card().guide.is_none());
}
