#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The sizes the App ships with leave a session's box the room to lead with how far it got.

use sw_app::config::{FIT, LABEL_PX, VIEW};
use sw_app_core::{TextMeasure, card};
use sw_graph::DrawOp;
use sw_view::{Kind, ViewNode};

/// Wider than the workspace's face draws any of these texts.
struct Wide;

impl TextMeasure for Wide {
    fn width(&self, text: &str, px: f32) -> f32 {
        text.chars().count() as f32 * px * 0.6
    }
}

#[test]
fn a_sessions_box_leads_with_its_count_and_cuts_nothing() {
    let (w, h) = VIEW.sizes.progress;
    let node = ViewNode {
        id: "session".into(),
        parent: None,
        kind: Kind::Progress,
        label: "build-box-s2".into(),
        detail: "12 of 12 done (100%) · last active 09:15 UTC".into(),
        state: Some("running".into()),
        x: 0.0,
        y: 0.0,
        w,
        h,
    };
    let style = (LABEL_PX, 0x0000_00FF, 0xFFFF_FFFF);
    let said: Vec<(String, f32)> = card::lines(&node, [0.0, 0.0, w, h], style, &FIT, &Wide)
        .into_iter()
        .filter_map(|op| match op {
            DrawOp::FillText { text, size, .. } => Some((text, size)),
            _ => None,
        })
        .collect();
    let wanted = [
        ("build-box-s2 · running", LABEL_PX),
        ("12 of 12 done (100%)", FIT.lead_px),
        ("last active 09:15 UTC", LABEL_PX),
    ];
    assert_eq!(said, wanted.map(|(t, px)| (t.to_owned(), px)));
}
