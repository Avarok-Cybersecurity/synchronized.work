#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! A signed-in person without a connection: one sentence of what happened, said once, with
//! "Try again" beside it, on every section and with the sections still there.

mod pad_support;
mod support;
mod talk_world;

use citadel_app_sdk_types::calls::conversation::{ConversationCard, ConversationFace};
use sw_app_core::screen::{AppError, EmptyReason, Screen};
use sw_app_core::talk::{In, Out, action};
use sw_app_core::{NextAction, board_card};
use talk_world::dressed::*;
use talk_world::*;

const WHY: &str = "Your Citadel agent could not reach synchronized.work.";

fn unreached(asked: bool) -> ConversationCard {
    let error = AppError::OpenFailed {
        reason: "unavailable".into(),
    };
    board_card::of(&Screen::Connecting, Some(&error), asked).unwrap()
}

/// What the App says when the session could not be opened.
fn cut_off(w: &mut TalkWorld) {
    w.feed(In::Board(Some(Box::new(unreached(false)))));
    w.feed(In::Offline {
        why: Some(WHY.into()),
    });
}

/// Everything on the page, and how often it says `text`.
fn says(w: &TalkWorld, text: &str) -> usize {
    let face = match w.face.as_ref().unwrap() {
        ConversationFace::Card(c) => format!("{c:?}"),
        ConversationFace::View(v) => format!("{v:?}"),
    };
    format!("{face}{:?}", w.look).matches(text).count()
}

#[test]
fn with_no_machine_known_every_section_shows_the_one_card() {
    let mut w = dressed();
    w.start();
    let mut w = signed_in(w);
    cut_off(&mut w);
    for section in [action::BOTS, action::NOTES, action::BOARD] {
        w.act(section, None);
        let look = w.look.clone().unwrap();
        assert_eq!(look.sections.len(), 4, "{section}: the left bar stays");
        assert_eq!(look.section.as_deref(), Some(section));
        assert_eq!(look.add, None, "a machine cannot be set up now");
        assert_eq!((says(&w, WHY), says(&w, "Set up a machine")), (1, 0));
        assert_eq!(says(&w, "No bots yet"), 0, "nobody knows that");
        assert_eq!(w.card().actions[0].label, "Try again");
    }
    w.feed(In::Board(Some(Box::new(unreached(true)))));
    assert!(w.card().busy, "it tries");
}

#[test]
fn with_machines_known_they_stay_and_the_answer_is_beside_the_sentence() {
    let mut w = dressed_and_signed_in();
    cut_off(&mut w);
    for section in [action::NOTES, action::BOTS] {
        w.act(section, None);
        let notice = w.view().notice.clone().unwrap();
        assert_eq!(notice.text, format!("{WHY} Last updated"));
        let add = w.look.clone().unwrap().add.unwrap();
        assert_eq!((add.id.as_str(), says(&w, WHY)), ("retry", 1));
        assert!(w.view().actions.iter().all(|a| a.id != action::RETRY));
    }
    w.feed(In::Board(Some(Box::new(unreached(true)))));
    let notice = w.view().notice.clone().unwrap();
    assert_eq!(notice.text, "Connecting to synchronized.work. Last updated");
    assert_eq!(w.look.clone().unwrap().add, None);

    w.connect();
    assert_eq!(w.view().notice, None);
    assert_eq!(w.look.clone().unwrap().add.unwrap().id, action::SETUP);
}

#[test]
fn what_the_boards_card_offers_goes_to_the_board() {
    let mut w = dressed_and_signed_in();
    w.feed(In::Board(Some(Box::new(unreached(false)))));
    w.act(action::BOARD, None);
    w.act("open-site", None);
    let copy = Out::OnBoard {
        action: NextAction::OpenSite,
        text: None,
    };
    assert_eq!(w.on_board, [copy]);
}

#[test]
fn a_project_is_linked_by_signing_out_from_its_own_card() {
    let mut w = dressed_and_signed_in();
    let shut = Screen::Empty(EmptyReason::SignedIn);
    w.feed(In::Board(board_card::of(&shut, None, false).map(Box::new)));
    w.act(action::BOARD, None);
    assert_eq!(w.card().actions[0].label, "Sign this app out");
    w.act(action::SIGN_OUT, None);
    assert_eq!(w.card().heading, "Sign this app out?");
    w.act(action::STAY, None);
    assert_eq!(w.card().heading, "No project is linked here");
}
