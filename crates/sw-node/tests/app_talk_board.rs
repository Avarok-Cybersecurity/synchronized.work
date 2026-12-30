#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The project board of an app that is signed in for the conversation: the node takes no link
//! code from it (`app_device`), so the board says how to link instead of asking for one.

mod pad_support;
mod support;
mod talk_world;

#[path = "../../sw-app-core/tests/support/mod.rs"]
mod app_support;

use app_support::{FixedAdvance, app, connected, granted, sent};
use citadel_app_sdk_types::calls::conversation::ConversationEvent;
use sw_app_core::talk::{In, Now, System, Talk, action};
use sw_app_core::{App, CanvasAbi, DrawCommand, Input};
use sw_protocol::payload::Payload;
use talk_world::{TalkWorld, config};

#[derive(Debug)]
struct Computer(Now);

impl System for Computer {
    fn now(&mut self) -> Result<Now, String> {
        Ok(self.0)
    }
    fn random(&mut self, len: usize) -> Result<Vec<u8>, String> {
        Ok(vec![7; len])
    }
}

/// Opened with what `w`'s computer keeps, never linked, and on its board.
fn on_its_board(w: &TalkWorld) -> App<FixedAdvance> {
    let mut app = app(granted(true, false), CanvasAbi::Cw5)
        .with_talk(Talk::new(config()), Box::new(Computer(w.computer.now)));
    connected(&mut app, None);
    for key in ["talk/issuer", "talk/device"] {
        let value = Ok(w.kept.get(key).cloned());
        app.handle(Input::Talk(In::Kept { key, value }));
    }
    let id = action::BOARD.into();
    app.handle(Input::Talk(In::Did(ConversationEvent::Action {
        id,
        text: None,
    })));
    app.handle(Input::Frame { dt_ms: 500.0 });
    app
}

fn regions(app: &App<FixedAdvance>) -> Vec<String> {
    let commands = &app.frame().expect("the board is drawn").commands;
    let labels = commands.iter().filter_map(|c| match c {
        DrawCommand::Region { label, .. } => Some(label.clone()),
        _ => None,
    });
    labels.collect()
}

fn redeems(app: &mut App<FixedAdvance>) -> bool {
    let typed = "K7M2Q9XW".chars().map(String::from);
    let keys: Vec<String> = typed.chain(["Enter".to_owned()]).collect();
    keys.into_iter().any(|key| {
        let effects = app.handle(Input::Key { key });
        sent(&effects).iter().any(|p| matches!(p, Payload::Link(_)))
    })
}

#[test]
fn a_signed_in_app_does_not_ask_for_a_code_the_node_would_not_take() {
    let mut app = on_its_board(&TalkWorld::signed_in());
    assert!(
        !regions(&app).contains(&"Link".to_owned()),
        "{:?}",
        regions(&app)
    );
    assert!(!redeems(&mut app));
}

#[test]
fn signed_out_it_asks_for_one() {
    let mut app = on_its_board(&TalkWorld::new());
    assert!(
        regions(&app).contains(&"Link".to_owned()),
        "{:?}",
        regions(&app)
    );
    assert!(redeems(&mut app));
}
