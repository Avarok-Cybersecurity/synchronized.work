#![allow(clippy::unwrap_used, clippy::panic)] // tests fail loudly by design

//! Added for oneself alone, the app opens in more than one place. It has one link in all of them,
//! apart from the links of pages, and says of its notes what is so.

mod support;

use support::*;
use sw_app_core::panel::{Notes, Panel, PanelKind};
use sw_app_core::*;
use sw_graph::{DrawOp, Motion};
use sw_protocol::payload::Payload;

fn personal(node_id: &str) -> App<FixedAdvance> {
    let mut ctx = ctx(granted(true, true), CanvasAbi::Cw5, Motion::Lite);
    ctx.node_id = node_id.into();
    ctx.scope = Scope::SelfOnly {
        username: "alice".into(),
    };
    App::new(ctx, config(), FixedAdvance)
}

#[test]
fn it_reads_one_link_wherever_it_opens() {
    for node in ["workspace-root", NODE] {
        let start = personal(node).start();
        assert!(start.contains(&Effect::ReadUserStorage {
            key: "sw-link/self".into()
        }));
    }
}

#[test]
fn a_code_joins_the_member_and_not_the_page_it_was_typed_on() {
    let mut app = personal(NODE);
    connected(&mut app, None);
    let mut out = Vec::new();
    for key in ["A", "B", "C", "D", "1", "2", "3", "4", "Enter"] {
        out.extend(app.handle(Input::Key { key: key.into() }));
    }
    let Some(Payload::Link(link)) = sent(&out).into_iter().next() else {
        panic!("no LINK_REDEEM: {out:?}")
    };
    assert_eq!(link.node_id.as_deref(), Some("self"));
}

#[test]
fn its_notes_are_said_to_be_ones_own() {
    let said = |personal| {
        let size = Size {
            width: 800.0,
            height: 600.0,
        };
        let notes = Notes::Open(Vec::new());
        let ops = Panel::new(PanelKind::Notes).ops(
            &notes,
            personal,
            &theme(Motion::Lite),
            size,
            &FixedAdvance,
        );
        let words = ops.iter().filter_map(|op| match op {
            DrawOp::FillText { text, .. } => Some(text.as_str()),
            _ => None,
        });
        words.collect::<Vec<_>>().join(" ")
    };
    assert!(
        said(true).contains("Only you see these notes."),
        "{}",
        said(true)
    );
    assert!(
        said(false).contains("Everyone with this page can read"),
        "{}",
        said(false)
    );
}
