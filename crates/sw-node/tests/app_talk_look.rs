#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The conversation where the page draws looks: its sections, the bots as the page may picture
//! them, and a setup that says a machine is there only once it is.

mod pad_support;
mod support;
mod talk_world;

use citadel_app_sdk_types::calls::conversation::{
    ConversationBot, ConversationComposer, ConversationLayout, ConversationSkin,
    ConversationStatusKind as Kind,
};
use sw_app_core::talk::{In, LATE_MS, LINE, Talk, action, fingerprint};
use talk_world::*;

/// A third machine of the same person, not signed in yet.
const M3: u8 = 6;

fn dressed() -> TalkWorld {
    let mut w = TalkWorld::new();
    w.dressed = true;
    w.talk = Talk::new(config()).dressed(true);
    w
}

fn signed_in(mut w: TalkWorld) -> TalkWorld {
    w.act(action::SIGN_IN, None);
    w.act(action::ENTER, Some(CODE));
    w
}

fn dressed_and_signed_in() -> TalkWorld {
    let mut w = dressed();
    w.start();
    w.connect();
    signed_in(w)
}

fn kid(w: &TalkWorld, who: u8) -> String {
    hex(&sw_crypto::kid_of(w.pad.dev(who).sign.public_key()))
}

fn status(w: &TalkWorld) -> (Kind, String) {
    let status = w.card().guide.as_ref().unwrap().status.clone().unwrap();
    (status.kind, status.text)
}

#[test]
fn where_the_page_draws_no_looks_the_conversation_is_as_it_was() {
    let mut w = TalkWorld::signed_in();
    let note = w.note(M1, &[M2], (Some("claude"), "build is green"), None);
    w.send(M1, &note);
    assert_eq!((&w.look, &w.row(&note).bot), (&None, &None));
    w.act(action::BOTS, None);
    w.act(action::SETUP, None);
    assert!(w.view().parties.iter().all(|p| p.bot.is_none()));
    assert_eq!(
        w.view().parties.len(),
        2,
        "control: the machines, not tiles"
    );
}

#[test]
fn a_dressed_conversation_names_its_sections_and_claims_nothing_for_a_bot() {
    let mut w = dressed_and_signed_in();
    let look = w.look.clone().unwrap();
    assert_eq!(look.skin, ConversationSkin::Landscape);
    let ids: Vec<&str> = look.sections.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["bots", "notes", "board", "setup"]);
    assert_eq!(look.section.as_deref(), Some("notes"));
    assert!(!look.loading);
    assert_eq!(look.add.unwrap().id, action::SETUP);

    let note = w.note(M1, &[M2], (Some("claude"), "build is green"), None);
    w.send(M1, &note);
    let bot = ConversationBot {
        key: format!("{}/claude", kid(&w, M1)),
        claim: None,
    };
    assert_eq!(w.row(&note).bot, Some(bot));
    let plain = w.note(M2, &[M1], (None, "no agent named"), None);
    w.send(M2, &plain);
    assert_eq!(w.row(&plain).bot, None, "control: a machine is not a bot");
}

#[test]
fn the_bots_are_a_tile_each_with_the_picture_their_notes_have() {
    let mut w = dressed_and_signed_in();
    let note = w.note(M1, &[M2], (Some("claude"), "build is green"), None);
    w.send(M1, &note);
    w.answer(M2, &note, (Some("codex"), "taking it"), true);
    w.act(action::BOTS, None);
    let look = w.look.clone().unwrap();
    assert_eq!(look.layout, ConversationLayout::Tiles);
    assert_eq!(look.section.as_deref(), Some("bots"));
    assert_eq!(look.subtitle, "2 bots on 2 machines");
    let view = w.view();
    assert_eq!(view.composer, ConversationComposer::Absent);
    let mut names: Vec<&str> = view.parties.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["claude", "codex"]);
    let tile = view.parties.iter().find(|p| p.name == "claude").unwrap();
    assert_eq!(tile.lines, [format!("on {}", w.name(M1))]);
    assert_eq!(tile.bot, w.row(&note).bot);
    assert_eq!(view.asides[1].heading, "Machines");

    w.act(action::NOTES, None);
    assert_eq!(w.view().parties.len(), 2);
    assert!(w.view().parties.iter().all(|p| p.bot.is_none()));
}

#[test]
fn setup_shows_the_line_and_says_done_only_when_a_new_machine_is_there() {
    let mut w = dressed_and_signed_in();
    w.act(action::SETUP, None);
    assert_eq!(w.card().heading, "Set up a machine");
    let steps = w.card().guide.as_ref().unwrap().steps.clone();
    assert_eq!(steps[0].copy.as_ref().unwrap().text, LINE);
    assert_eq!(status(&w).0, Kind::Waiting);
    assert!(w.talk.wants_frames());

    // A machine that was there already says something: that is no new machine.
    let note = w.note(M1, &[M2], (Some("claude"), "still here"), None);
    w.send(M1, &note);
    w.tick(LATE_MS - 1000);
    assert_eq!(status(&w).0, Kind::Waiting);
    assert!(w.card().words.is_empty());
    w.tick(1000);
    let (kind, text) = status(&w);
    assert_eq!(kind, Kind::Late);
    assert!(text.starts_with("Nothing after two minutes."), "{text}");

    let sent = w.pad.enrol(M3);
    w.deliver(sent);
    let (kind, text) = status(&w);
    assert_eq!(kind, Kind::Done);
    assert!(
        text.starts_with(&format!("{} is here.", w.name(M3))),
        "{text}"
    );
    assert_eq!(w.card().words, fingerprint(&kid(&w, M3)));
    assert_eq!(w.card().words.len(), 6);
    assert!(w.log.is_empty(), "{:?}", w.log);
}

#[test]
fn setup_started_while_not_connected_does_not_pretend_to_wait() {
    let mut w = dressed_and_signed_in();
    w.disconnect();
    w.act(action::SETUP, None);
    let (kind, text) = status(&w);
    assert_eq!(kind, Kind::Late);
    assert!(text.starts_with("Not connected"), "{text}");
}

#[test]
fn nothing_is_said_of_machines_the_node_has_not_listed_yet() {
    let mut w = dressed();
    w.start();
    let mut w = signed_in(w);
    assert!(w.view().parties.is_empty());
    assert_eq!(
        w.view().empty.text,
        "Not connected, so your machines are not shown yet."
    );
    assert_eq!(w.view().composer, ConversationComposer::Absent);
    assert!(!w.look.as_ref().unwrap().loading);

    w.deaf = true;
    w.feed(In::Online {
        cid: pad_support::APP_CID,
    });
    assert!(
        w.look.as_ref().unwrap().loading,
        "asked, and not answered yet"
    );
    assert!(!w.view().empty.text.contains("No machine"));

    w.deaf = false;
    w.disconnect();
    w.connect();
    assert!(!w.look.as_ref().unwrap().loading);
    assert_eq!(w.view().parties.len(), 2);
}
