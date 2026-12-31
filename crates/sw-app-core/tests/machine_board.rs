#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Where the page draws looks, the canvas is the tree's alone: every other state of the board is
//! a card of the page's, with one sentence of what happened and one main action.

mod support;

use citadel_app_sdk_types::calls::conversation::{
    ConversationCard, ConversationEvent, ConversationFace,
};
use citadel_identity::MlDsa65Pk;
use support::*;
use sw_app_core::talk::{In, Now, Out, SignInConfig, System, Talk, action};
use sw_app_core::*;
use sw_protocol::payload::Payload;

#[derive(Debug)]
struct Computer;

impl System for Computer {
    fn now(&mut self) -> Result<Now, String> {
        Ok(Now {
            ms: 1_795_000_000_000,
        })
    }
    fn random(&mut self, len: usize) -> Result<Vec<u8>, String> {
        Ok(vec![7; len])
    }
}

/// The app where the page draws looks, not signed in, and all it asked of the host.
struct Page {
    app: App<FixedAdvance>,
    all: Vec<Effect>,
}

impl Page {
    fn new(record: Option<Vec<u8>>) -> Self {
        let config = SignInConfig {
            issuer: "work.avarok.net".into(),
            issuer_key: MlDsa65Pk::from_bytes(&[7; 1952]).unwrap(),
            through: "synchronized.work".into(),
            return_url: "https://work.avarok.net/sign-in/code".into(),
            device_name: "citadel-app".into(),
        };
        let talk = Talk::new(config).dressed(true);
        let app = app(granted(true, false), CanvasAbi::Cw5).with_talk(talk, Box::new(Computer));
        let mut page = Self {
            app,
            all: Vec::new(),
        };
        page.all = page.app.start();
        let (key, value) = ("talk/device", Ok(None));
        page.feed(Input::Talk(In::Kept { key, value }));
        page.feed(Input::LinkLoaded { record });
        page
    }

    fn feed(&mut self, input: Input) {
        let effects = self.app.handle(input);
        self.all.extend(effects);
    }

    fn connect(&mut self) {
        self.feed(Input::SessionOpened {
            cid: 7,
            status: HostSessionStatus::Connected,
        });
    }

    fn refuse(&mut self, reason: &str) {
        self.feed(Input::SessionOpenFailed {
            reason: reason.into(),
        });
    }

    fn act(&mut self, id: &str, text: Option<&str>) {
        let (id, text) = (id.into(), text.map(str::to_owned));
        self.feed(Input::Talk(In::Did(ConversationEvent::Action { id, text })));
    }

    /// What the page shows now: a card, or `None` for the canvas.
    fn card(&self) -> Option<ConversationCard> {
        self.all.iter().rev().find_map(|e| match e {
            Effect::Talk(Out::Show(face, look)) => {
                assert!(look.is_some(), "every face is dressed");
                match face.as_ref() {
                    ConversationFace::Card(c) => Some(Some(c.clone())),
                    ConversationFace::View(_) => panic!("not signed in"),
                }
            }
            Effect::Talk(Out::Board) => Some(None),
            _ => None,
        })?
    }

    fn labels(&self) -> Vec<String> {
        let card = self.card().unwrap();
        card.actions.into_iter().map(|a| a.label).collect()
    }
}

#[test]
fn a_board_that_cannot_be_reached_is_a_card_and_never_a_drawing() {
    let mut page = Page::new(Some(linked_to("p1")));
    assert_eq!(page.card().unwrap().heading, copy::CONNECTING_TITLE);
    page.refuse("unavailable");
    let card = page.card().unwrap();
    assert_eq!(card.heading, copy::ERROR_TITLE);
    assert_eq!(
        card.lines[0],
        "Your Citadel agent could not reach synchronized.work."
    );
    assert!(card.lines[1].starts_with(copy::AGAIN_BY_ITSELF));
    assert_eq!(
        page.labels(),
        ["Try again", copy::ACTION_OPEN_SITE, "Your machines"]
    );
    page.feed(Input::Frame { dt_ms: 16.0 });
    assert_eq!(draws(&page.all), 0);
}

#[test]
fn the_tree_takes_the_place_as_soon_as_it_is_there_and_gives_it_back() {
    let mut page = Page::new(Some(linked_to("p1")));
    page.refuse("unavailable");
    page.act("retry", None);
    assert!(page.card().unwrap().busy, "the attempt is under way");
    page.connect();
    page.feed(Input::SessionMessage {
        body: task("p1", 1, "p1", "Ship it"),
    });
    assert_eq!((page.card(), page.app.screen()), (None, &Screen::Live));
    page.feed(Input::Frame { dt_ms: 16.0 });
    assert!(draws(&page.all) > 0);

    let reason = "server_gone".into();
    page.feed(Input::SessionState {
        status: HostSessionStatus::Closed { reason },
    });
    let card = page.card().unwrap();
    assert_eq!(card.lines[0], "The session to synchronized.work closed.");
    assert!(card.lines[1].ends_with("Reason reported: server_gone."));
}

#[test]
fn an_attempt_nobody_asked_for_does_not_blink() {
    let mut page = Page::new(Some(linked_to("p1")));
    page.refuse("unavailable");
    let before = page.card();
    let shown = page.all.len();
    page.feed(Input::Frame {
        dt_ms: PAUSES_MS[0] as f32,
    });
    assert_eq!(page.app.screen(), &Screen::Connecting, "it tries");
    page.refuse("unavailable");
    let again = page.all[shown..].iter();
    let faces = again.filter(|e| matches!(e, Effect::Talk(Out::Show(..))));
    assert_eq!((faces.count(), page.card()), (0, before));
}

#[test]
fn a_version_apart_is_said_as_such() {
    let mut page = Page::new(Some(linked_to("p1")));
    page.refuse("server_outdated");
    let said = page.card().unwrap().lines.join(" ");
    assert!(said.starts_with("synchronized.work needs an update"));
    assert!(!said.contains("online"), "{said}");
}

#[test]
fn a_link_code_is_typed_on_the_card_and_a_half_one_is_not_sent() {
    let mut page = Page::new(None);
    page.connect();
    page.act(action::BOARD, None);
    let card = page.card().unwrap();
    assert_eq!(card.heading, copy::LINK_CARD_TITLE);
    assert!(card.field.is_some());
    page.act("submit-code", Some("ABCD12345"));
    assert_eq!(page.card().unwrap().error.unwrap(), copy::LINK_INCOMPLETE);
    page.act("submit-code", Some(" abcd-1234 "));
    let links: Vec<String> = sent(&page.all)
        .into_iter()
        .filter_map(|p| match p {
            Payload::Link(l) => Some(l.code),
            _ => None,
        })
        .collect();
    assert_eq!(links, ["abcd1234"]);
    assert!(page.card().unwrap().busy);
    let Screen::NeedsLink(l) = page.app.screen() else {
        panic!()
    };
    let body = receipt(l.pending.unwrap(), false, "", Some("InviteInvalid"));
    page.feed(Input::SessionMessage { body });
    let card = page.card().unwrap();
    assert_eq!(card.error.as_deref(), Some(copy::LINK_REFUSED));
    assert!(!card.busy);

    page.act(action::NOTES, None);
    assert_eq!(page.card().unwrap().heading, "See your bots work together");
}
