#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The search for a Task and the Project's notes: opened from the tree by button or key, typed
//! in, answered by the binding, and closed again.

mod support;

use support::*;
use sw_app_core::panel::{Note, Notes};
use sw_app_core::*;
use sw_graph::Motion;
use sw_model::search::Found;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn live(notes: bool) -> (App<FixedAdvance>, Vec<Effect>) {
    let mut g = granted(true, true);
    (g.storage_local, g.topics) = (notes, notes);
    let mut app = App::new(ctx(g, CanvasAbi::Cw5, Motion::Lite), config(), FixedAdvance);
    connected(&mut app, Some(linked_to("p1")));
    let mut out = Vec::new();
    for body in [
        task("p1", 1, "p1", "Ship it"),
        task("p1", 2, "t2", "Write docs"),
    ] {
        out.extend(app.handle(Input::SessionMessage { body }));
    }
    (app, out)
}

fn press(app: &mut App<FixedAdvance>, id: &str) -> Vec<Effect> {
    app.handle(Input::Activate { id: id.into() })
}

fn type_in(app: &mut App<FixedAdvance>, text: &str) -> Vec<Effect> {
    let keys = text.chars().map(String::from);
    keys.flat_map(|key| app.handle(Input::Key { key }))
        .collect()
}

fn labels(app: &App<FixedAdvance>) -> Vec<String> {
    let regions = app.frame().unwrap().commands.iter();
    regions
        .filter_map(|c| match c {
            DrawCommand::Region { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect()
}

fn texts(app: &App<FixedAdvance>) -> String {
    let texts = app.frame().unwrap().commands.iter();
    texts
        .filter_map(|c| match c {
            DrawCommand::FillText { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn found(title: &str) -> Found {
    Found {
        id: "t2".into(),
        title: title.into(),
        path: vec!["Ship it".into()],
    }
}

#[test]
fn typing_searches_the_tasks_on_the_page_and_shows_where_each_is() {
    let (mut app, _) = live(false);
    assert!(labels(&app).contains(&copy::ACTION_FIND_TASK.to_owned()));
    assert!(!labels(&app).contains(&copy::ACTION_OPEN_NOTES.to_owned()));
    press(&mut app, "find-task");
    let out = type_in(&mut app, "docs");
    let Some(Effect::FindTasks { tasks, question }) = out.last_find() else {
        panic!("{out:?}")
    };
    assert_eq!((question.as_str(), tasks.len()), ("docs", 2));
    app.handle(Input::TasksFound {
        question: "doc".into(),
        found: Ok(vec![found("An answer to an older question")]),
        more: false,
    });
    assert!(!texts(&app).contains("older question"));
    app.handle(Input::TasksFound {
        question: "docs".into(),
        found: Ok(vec![found("Write docs")]),
        more: false,
    });
    assert!(labels(&app).contains(&"Write docs, Ship it".to_owned()));
    app.handle(Input::TasksFound {
        question: "docs".into(),
        found: Ok(vec![Found {
            path: vec![],
            ..found("Ship it")
        }]),
        more: false,
    });
    assert!(labels(&app).contains(&"Ship it".to_owned()));
    app.handle(Input::TasksFound {
        question: "docs".into(),
        found: Ok(vec![]),
        more: false,
    });
    assert!(texts(&app).contains(copy::FIND_NOTHING));
    app.handle(Input::Key {
        key: "Escape".into(),
    });
    assert!(app.panel().is_none() && labels(&app).contains(&"Write docs".to_owned()));
}

trait LastFind {
    fn last_find(&self) -> Option<&Effect>;
}

impl LastFind for Vec<Effect> {
    fn last_find(&self) -> Option<&Effect> {
        let mut all = self.iter().rev();
        all.find(|e| matches!(e, Effect::FindTasks { .. }))
    }
}

#[test]
fn a_task_that_changes_while_searching_is_searched_again() {
    let (mut app, _) = live(false);
    press(&mut app, "find-task");
    type_in(&mut app, "guide");
    let out = app.handle(Input::SessionMessage {
        body: task("p1", 3, "t3", "Install guide"),
    });
    let Some(Effect::FindTasks { tasks, .. }) = out.last_find() else {
        panic!("{out:?}")
    };
    assert_eq!(tasks.len(), 3);
}

#[test]
fn the_shared_folder_is_opened_once_and_only_where_it_is_allowed() {
    let opens = |out: &[Effect]| {
        let opens = out.iter().filter(|e| matches!(e, Effect::OpenNotes { .. }));
        opens.count()
    };
    assert_eq!(opens(&live(true).1), 1);
    let (app, out) = live(false);
    assert_eq!((opens(&out), app.notes()), (0, &Notes::Closed));
}

#[test]
fn a_note_is_saved_to_the_project_and_everyones_are_listed_newest_first() {
    let (mut app, _) = live(true);
    let note = |from: &str, text: &str| Note {
        from: from.into(),
        text: text.into(),
    };
    app.handle(Input::Notes { notes: vec![] });
    press(&mut app, "open-notes");
    assert!(texts(&app).contains(copy::NOTES_NONE));
    type_in(&mut app, "  ");
    assert!(
        press(&mut app, "save-note")
            .iter()
            .all(|e| !matches!(e, Effect::AddNote { .. }))
    );
    type_in(&mut app, "ship on Friday");
    let out = app.handle(Input::Key {
        key: "Enter".into(),
    });
    let saved = Effect::AddNote {
        project: "p1".into(),
        text: "ship on Friday".into(),
    };
    assert!(out.contains(&saved), "{out:?}");
    let again = press(&mut app, "save-note");
    assert!(!again.contains(&saved), "asked for once");
    app.handle(Input::NoteSaved {
        result: Err("full".into()),
    });
    assert_eq!(
        app.panel().unwrap().typed,
        "  ship on Friday",
        "kept to try again"
    );
    assert!(texts(&app).contains("full"));
    assert!(press(&mut app, "save-note").contains(&saved));
    app.handle(Input::NoteSaved { result: Ok(()) });
    assert_eq!(app.panel().unwrap().typed, "");
    app.handle(Input::Notes {
        notes: vec![note("alice", "ship on Friday"), note("bob", "or Monday")],
    });
    let shown = labels(&app);
    let at = |l: &str| shown.iter().position(|s| s == l).unwrap();
    assert!(at("or Monday, bob") < at("ship on Friday, alice"));
    app.handle(Input::NotesFailed {
        reason: "quota".into(),
    });
    assert!(texts(&app).contains("quota"));
}

#[test]
fn an_open_folder_keeps_frames_on_and_other_peoples_text_stays_in_the_pane() {
    let (mut app, _) = live(true);
    let long = "\u{202e}wide ".repeat(400);
    let out = app.handle(Input::Notes {
        notes: vec![
            Note {
                from: long.clone(),
                text: "short".into()
            };
            90
        ],
    });
    assert!(out.contains(&Effect::RequestFrames { on: true }), "{out:?}");
    press(&mut app, "open-notes");
    assert_eq!(app.screen(), &Screen::Live, "the frame was drawn");
    let size = app.ctx().size;
    for c in &app.frame().unwrap().commands {
        if let DrawCommand::Region { y, h, .. } = c {
            assert!(y + h <= size.height, "{c:?}");
        }
    }
}

#[test]
fn a_search_goes_on_frame_by_frame_until_every_task_is_read() {
    let (mut app, _) = live(false);
    press(&mut app, "find-task");
    type_in(&mut app, "docs");
    let answer = |more| Input::TasksFound {
        question: "docs".into(),
        found: Ok(vec![]),
        more,
    };
    app.handle(answer(true));
    for _ in 0..5 {
        let out = app.handle(Input::Frame { dt_ms: 1000.0 });
        assert!(out.last_find().is_some(), "{out:?}");
        app.handle(answer(true));
    }
    let shown = texts(&app);
    assert!(shown.contains(copy::FIND_READING) && !shown.contains(copy::FIND_NOTHING));
    app.handle(answer(false));
    let out = app.handle(Input::Frame { dt_ms: 1000.0 });
    assert!(out.last_find().is_none(), "{out:?}");
    assert!(texts(&app).contains(copy::FIND_NOTHING));
}
