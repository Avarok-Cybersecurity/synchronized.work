#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The conversation in the canvas's place: what the app opens with, and that each is left for
//! the other without losing it.

mod support;

use citadel_app_sdk_types::calls::conversation::{ConversationEvent, ConversationFace};
use support::*;
use sw_app_core::talk::{In, Now, Out, SignInConfig, System, Talk, action};
use sw_app_core::{App, CanvasAbi, Effect, Input};
use sw_protocol::payload::Payload;

#[derive(Debug)]
struct Computer;

impl System for Computer {
    fn now(&mut self) -> Result<Now, String> {
        Ok(Now {
            ms: 1_795_000_000_000,
            offset_min: 0,
        })
    }
    fn random(&mut self, len: usize) -> Result<Vec<u8>, String> {
        Ok(vec![7; len])
    }
}

fn talking() -> App<FixedAdvance> {
    let config = SignInConfig {
        issuer: "work.avarok.net".into(),
        return_url: "https://work.avarok.net/sign-in/code".into(),
        device_name: "citadel-app".into(),
    };
    app(granted(true, true), CanvasAbi::Cw5).with_talk(Talk::new(config), Box::new(Computer))
}

fn nothing(key: &'static str) -> Input {
    let value = Ok(None);
    Input::Talk(In::Kept { key, value })
}

fn shown(effects: &[Effect]) -> Option<String> {
    effects.iter().rev().find_map(|e| match e {
        Effect::Talk(Out::Show(face)) => Some(match face.as_ref() {
            ConversationFace::Card(c) => c.heading.clone(),
            ConversationFace::View(_) => "the conversation".into(),
        }),
        _ => None,
    })
}

fn did(id: &str) -> Input {
    Input::Talk(In::Did(ConversationEvent::Action {
        id: id.into(),
        text: None,
    }))
}

/// Nothing kept for the conversation; connected, with this link.
fn opened(app: &mut App<FixedAdvance>, record: Option<Vec<u8>>) -> Vec<Effect> {
    let mut all = connected(app, record);
    all.extend(app.handle(nothing("talk/issuer")));
    all.extend(app.handle(nothing("talk/device")));
    all
}

#[test]
fn without_a_project_the_app_opens_on_the_conversation() {
    let mut app = talking();
    let effects = opened(&mut app, None);
    assert!(app.talks());
    assert_eq!(shown(&effects).as_deref(), Some("See your machines talk"));
    let hellos = sent(&effects);
    let hellos = hellos.iter().filter(|p| matches!(p, Payload::Hello(_)));
    assert_eq!(hellos.count(), 1);
    assert_eq!(draws(&app.handle(Input::Frame { dt_ms: 16.0 })), 0);
}

#[test]
fn a_linked_project_opens_on_its_board_and_the_conversation_is_one_button_away() {
    let mut app = talking();
    let effects = opened(&mut app, Some(linked_to("p")));
    assert!(!app.talks() && shown(&effects).is_none());
    let label = "Your machines";
    let id = app.frame().unwrap().commands.iter().find_map(|c| match c {
        sw_app_core::DrawCommand::Region { id, label: l, .. } if l == label => Some(id.clone()),
        _ => None,
    });
    let id = id.expect("a button for the conversation");
    let effects = app.handle(Input::Activate { id });
    assert_eq!(shown(&effects).as_deref(), Some("See your machines talk"));

    let effects = app.handle(did(action::BOARD));
    assert!(!app.talks() && effects.contains(&Effect::Talk(Out::Board)));
    let later = app.handle(Input::Frame { dt_ms: 16.0 });
    assert_eq!(
        draws(&effects) + draws(&later),
        1,
        "the board is drawn again"
    );
}

#[test]
fn a_board_that_cannot_read_its_link_does_not_keep_the_conversation_away() {
    let mut app = talking();
    app.start();
    app.handle(nothing("talk/issuer"));
    app.handle(nothing("talk/device"));
    let effects = app.handle(Input::StorageFailed {
        reason: "offline".into(),
    });
    assert!(app.talks(), "{effects:?}");
}

#[test]
fn an_app_without_the_capabilities_is_as_it_was() {
    let mut app = app(granted(true, true), CanvasAbi::Cw5);
    let effects = connected(&mut app, None);
    assert!(!effects.iter().any(|e| matches!(e, Effect::Talk(_))));
    let mine = |c: &sw_app_core::DrawCommand| matches!(c, sw_app_core::DrawCommand::Region { label, .. } if label == "Your machines");
    assert!(!app.frame().unwrap().commands.iter().any(mine));
}

#[test]
fn a_closed_session_is_said_in_a_whole_sentence() {
    let mut app = talking();
    connected(&mut app, None);
    app.handle(nothing("talk/issuer"));
    app.handle(nothing("talk/device"));
    let effects = app.handle(Input::SessionState {
        status: sw_app_core::HostSessionStatus::Closed {
            reason: "server_gone".into(),
        },
    });
    let said = format!("{effects:?}{app:?}");
    assert!(
        said.contains("The session to synchronized.work closed."),
        "{said}"
    );
}
