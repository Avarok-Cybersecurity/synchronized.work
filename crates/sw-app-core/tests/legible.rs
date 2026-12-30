#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a member can read without pointing at anything: where the tree fits at full size, each
//! box holds its own name and state; on a narrower pane the same points are an outline whose
//! rows hold the whole name and the state; only what fits neither way is drawn small.

mod support;

use support::fit_checks::{self, Rect, overlap};
use support::*;
use sw_app_core::screens::{Composer, composer_footer};
use sw_app_core::*;
use sw_graph::Motion;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const DESKTOP: Size = Size {
    width: 1280.0,
    height: 800.0,
};
const PHONE: Size = Size {
    width: 390.0,
    height: 844.0,
};
const LINE: &str = "4 of 7 done (57%) · last active 09:45 UTC";

/// A Project with `n` Tasks and one Agent at work on the first, whose last line is [`LINE`].
fn at_work(pane: Size, n: u64) -> App<FixedAdvance> {
    let mut c = ctx(granted(true, true), CanvasAbi::Cw5, Motion::Lite);
    c.size = pane;
    // Boxes of the size the App ships with.
    c.theme.view.level_gap = 120.0;
    c.theme.view.sizes.project = (220.0, 64.0);
    c.theme.view.sizes.task = (220.0, 72.0);
    c.theme.view.sizes.progress = (200.0, 64.0);
    let mut app = App::new(c, config(), FixedAdvance);
    connected(&mut app, Some(linked_to("p1")));
    let mut bodies = vec![task("p1", 1, "p1", "Sample board")];
    bodies.extend((0..n).map(|i| task("p1", i + 2, &format!("t{i}"), &format!("Sample task {i}"))));
    bodies.extend(agent_with_line("p1", n + 2, "t0", LINE));
    for body in bodies {
        app.handle(Input::SessionMessage { body });
    }
    assert_eq!(app.screen(), &Screen::Live);
    app
}

fn commands(app: &App<FixedAdvance>) -> Vec<DrawCommand> {
    app.frame().unwrap().commands.clone()
}

fn size_of(texts: &[(String, Rect, f32)], wanted: &str) -> f32 {
    let at = texts.iter().find(|(t, ..)| t == wanted);
    at.unwrap_or_else(|| panic!("{wanted:?} is not among {texts:?}"))
        .2
}

/// The texts drawn above the footer, checked to be legible, apart and inside the pane.
fn texts(app: &App<FixedAdvance>) -> Vec<(String, Rect, f32)> {
    let (t, fit) = (theme(Motion::Lite), config().fit);
    let footer = composer_footer(Composer::ReadOnly, &t, app.ctx().size, &FixedAdvance).len();
    let s = fit_checks::shown(&commands(app), footer, fit.label_descent_em, &FixedAdvance);
    fit_checks::check(&s, app.ctx().size, fit.region_min, fit.label_min_px).unwrap();
    s.labels
}

fn said(texts: &[(String, Rect, f32)]) -> Vec<&str> {
    texts.iter().map(|(t, ..)| t.as_str()).collect()
}

#[test]
fn a_box_holds_its_name_and_its_state_where_the_tree_fits() {
    let app = at_work(DESKTOP, 2);
    let boxes: Vec<Rect> = commands(&app)
        .iter()
        .filter_map(|c| match c {
            DrawCommand::FillRect { x, y, w, h, .. } => Some([*x, *y, *w, *h]),
            _ => None,
        })
        .collect();
    let within = |r: &Rect, b: &Rect| {
        r[0] >= b[0] && r[1] >= b[1] && r[0] + r[2] <= b[0] + b[2] && r[1] + r[3] <= b[1] + b[3]
    };
    let texts = texts(&app);
    for wanted in [
        "Sample board",
        "Sample task 1",
        "agent-1 · running",
        "4 of 7 done (57%)",
    ] {
        let at = texts.iter().find(|(t, ..)| t == wanted);
        assert!(
            at.is_some_and(|(_, r, _)| boxes.iter().any(|b| within(r, b))),
            "{wanted:?} in {texts:?}"
        );
    }
}

#[test]
fn a_phone_reads_the_whole_line_and_the_state_in_an_outline() {
    let texts = texts(&at_work(PHONE, 2));
    let x = |wanted: &str| match texts.iter().find(|(t, ..)| t == wanted) {
        Some((_, r, _)) => r[0],
        None => panic!("{wanted:?} is not among {texts:?}"),
    };
    assert_eq!(
        x("agent-1 · running"),
        x(LINE),
        "how far it got is under its name"
    );
    assert!(
        x("Sample board") < x("Sample task 0") && x("Sample task 0") < x(LINE),
        "a point is indented under its parent"
    );
}

#[test]
fn a_fuller_outline_takes_one_text_row_and_keeps_names_and_state() {
    let app = at_work(PHONE, 20);
    let texts = texts(&app);
    let said = said(&texts);
    for i in 0..20 {
        assert!(
            said.contains(&format!("Sample task {i}").as_str()),
            "{said:?}"
        );
    }
    assert!(said.contains(&"agent-1 · running"), "{said:?}");
    assert!(
        said.iter().any(|t| t.starts_with("4 of 7 done (57%)")),
        "{said:?}"
    );
}

#[test]
fn every_row_of_an_outline_is_a_target_of_its_own() {
    for tasks in [2, 20] {
        let regions: Vec<Rect> = commands(&at_work(PHONE, tasks))
            .iter()
            .filter_map(|c| match c {
                DrawCommand::Region { x, y, w, h, .. } => Some([*x, *y, *w, *h]),
                _ => None,
            })
            .collect();
        assert!(regions.len() > tasks as usize);
        for (i, a) in regions.iter().enumerate() {
            assert!(regions[i + 1..].iter().all(|b| !overlap(*a, *b)));
        }
    }
}

#[test]
fn how_far_a_session_got_is_the_largest_text_of_the_tree() {
    let texts = texts(&at_work(DESKTOP, 2));
    let lead = size_of(&texts, "4 of 7 done (57%)");
    assert!(
        texts
            .iter()
            .all(|(t, _, px)| t == "4 of 7 done (57%)" || *px < lead),
        "{texts:?}"
    );
}

#[test]
fn the_owner_is_named_once_and_no_level_repeats_them() {
    for pane in [DESKTOP, PHONE] {
        let app = at_work(pane, 2);
        let id = ALICE.to_owned();
        let texts = texts(&app);
        let named: Vec<&str> = said(&texts)
            .into_iter()
            .filter(|t| t.contains(&id[..8]))
            .collect();
        assert_eq!(named, [format!("2 tasks · Owner {}", &id[..8])]);
        let boards = said(&texts)
            .iter()
            .filter(|t| **t == "Sample board")
            .count();
        assert_eq!(boards, 1, "the project is one box");
    }
}

#[test]
fn a_screen_reader_hears_a_session_whole() {
    let c = commands(&at_work(PHONE, 2));
    let heard = format!("agent-1, running: {LINE}");
    let regions = c
        .iter()
        .filter(|c| matches!(c, DrawCommand::Region { label, .. } if *label == heard));
    assert_eq!(regions.count(), 1);
}
