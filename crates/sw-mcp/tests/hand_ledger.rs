#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a hand-off's notes say, and what a machine keeps of them.

use sw_mcp::hand::ledger::{Event, Ledger, name_for};
use sw_mcp::hand::news::{Whom, whom};
use sw_mcp::hand::text::*;
use sw_model::handoff::{Actor, State, Step};

const MAC: &str = "aa";
const DGX: &str = "bb";
const AT: u64 = 1_795_000_000_000;

fn kid(of: &str) -> String {
    of.repeat(32)
}

fn brief() -> Brief {
    Brief {
        goal: "count the tests".into(),
        known: Some("line one\nline two: \"quoted\"".into()),
        repo: None,
        files: vec![],
        limits: None,
        not_to_touch: None,
        done_means: "the number".into(),
        answer_by_ms: AT + 60_000,
        quiet_minutes: 20,
        for_machine: kid(DGX),
        for_agent: "bob".into(),
    }
}

fn event(machine: &str, agent: &str, step: Step, turn: u32) -> Event {
    let content = if step == Step::Offered {
        Content::Brief(brief())
    } else {
        Content::Said(Said::default())
    };
    Event {
        machine: kid(machine),
        agent: Some(agent.into()),
        step,
        turn,
        at: AT + u64::from(turn),
        content,
    }
}

fn message(e: &Event) -> Message {
    Message {
        hand: name_for(&kid(MAC), [1, 2, 3, 4]),
        step: e.step,
        turn: e.turn,
        at: e.at,
        content: e.content.clone(),
    }
}

#[test]
fn a_fact_comes_back_from_its_note_as_it_was() {
    let mut finished = event(DGX, "bob", Step::Finished, 2);
    finished.content = Content::Said(Said {
        seen: vec!["`cargo test`\n412 passed".into()],
        machine: Some(Report::Quiet {
            since_ms: 5,
            session_open: true,
        }),
        ..Said::default()
    });
    for e in [event(MAC, "ada", Step::Offered, 0), finished] {
        let sent = message(&e);
        let text = sent.to_text("mac/ada offers a job").unwrap();
        assert!(
            text.body.starts_with("mac/ada offers a job\n"),
            "readable as a note"
        );
        assert_eq!(Message::of(&text.body, &text.refs), Some(sent));
    }
}

#[test]
fn a_note_that_only_looks_like_one_stays_a_note() {
    let text = message(&event(MAC, "ada", Step::Offered, 0))
        .to_text("x")
        .unwrap();
    let is = |body: &str, refs: &[String]| Message::of(body, refs).is_some();
    assert!(is(&text.body, &text.refs), "control");
    assert!(!is(&text.body, &text.refs[..1]));
    assert!(!is(&format!("{}\nmore: 1", text.body), &text.refs));
    assert!(!is(&format!("{}\ngoal: \"again\"", text.body), &text.refs));
    let twice = [text.refs.clone(), vec!["sw-step:taken:1:5".into()]].concat();
    assert!(!is(&text.body, &twice));
    for step in [
        "sw-step:taken",
        "sw-step:taken:1",
        "sw-step:taken:1:5:6",
        "sw-step:won:1:5",
    ] {
        assert!(!is("x", &[text.refs[0].clone(), step.into()]), "{step}");
    }
    assert!(is("x", &[text.refs[0].clone(), "sw-step:taken:1:5".into()]));
}

/// Two machines that heard the same, in another order and some of it twice, have the same.
#[test]
fn both_machines_come_to_the_same() {
    let hand = name_for(&kid(MAC), [1, 2, 3, 4]);
    let said = [
        event(MAC, "ada", Step::Offered, 0),
        event(DGX, "bob", Step::Taken, 1),
        event(MAC, "ada", Step::Cancelled, 1),
        event(DGX, "bob", Step::Finished, 2),
    ];
    let mut all = Vec::new();
    for order in 0..said.len().pow(4) {
        let mut ledger = Ledger::default();
        for i in 0..4 {
            let e = &said[order / said.len().pow(i) % said.len()];
            ledger.add(&hand, e.clone()).unwrap();
        }
        for e in &said {
            ledger.add(&hand, e.clone()).unwrap();
        }
        all.push(ledger.hands.remove(&hand).unwrap());
    }
    assert!(all.iter().all(|h| *h == all[0]));
    let now = all[0].standing(&hand).unwrap();
    assert_eq!((now.state, now.turn), (State::Cancelled, 1));
    // No other machine opens a hand-off of that name.
    let mut other = Ledger::default();
    other
        .add(&hand, event("cc", "eve", Step::Offered, 0))
        .unwrap();
    assert_eq!(other.standing(&hand), None);
}

#[test]
fn a_ledger_forgets_what_is_over_and_keeps_work_in_progress() {
    let hand = name_for(&kid(MAC), [0; 4]);
    let mut ledger = Ledger::default();
    for e in [
        event(MAC, "ada", Step::Offered, 0),
        event(DGX, "bob", Step::Taken, 1),
    ] {
        ledger.add(&hand, e).unwrap();
    }
    assert_eq!(ledger.held_by(&kid(DGX)), 1);
    assert_eq!(ledger.held_by(&kid(MAC)), 0);
    ledger.prune(AT + 1_000_000, 1000);
    assert_eq!(ledger.hands.len(), 1);
    ledger
        .add(&hand, event(DGX, "bob", Step::Finished, 2))
        .unwrap();
    ledger
        .add(&hand, event(MAC, "ada", Step::Checked, 3))
        .unwrap();
    ledger.prune(AT + 500, 1000);
    assert_eq!(ledger.hands.len(), 1);
    ledger.prune(AT + 1_000_000, 1000);
    assert_eq!(ledger.hands.len(), 0);
}

#[test]
fn an_agent_is_told_only_what_needs_it() {
    let arrived = |listens| Said {
        machine: Some(Report::Arrived {
            listens,
            looked_ms: None,
        }),
        ..Said::default()
    };
    let told = |by, step, said: Option<&Said>| {
        let Whom { offerer, taker } = whom(by, step, said);
        (offerer, taker)
    };
    let machine = Actor::TakerMachine;
    let at_once = arrived(Listens::AtOnce);
    let nobody = arrived(Listens::NotRunning);
    assert_eq!(told(machine, Step::Arrived, Some(&at_once)), (false, false));
    assert_eq!(told(machine, Step::Arrived, Some(&nobody)), (true, false));
    assert_eq!(told(Actor::Taker, Step::Finished, None), (true, false));
    assert_eq!(told(Actor::Offerer, Step::SentBack, None), (false, true));
    assert_eq!(told(Actor::Offerer, Step::Checked, None), (false, false));
    assert_eq!(told(Actor::Person, Step::Cancelled, None), (true, true));
}

#[test]
fn a_brief_of_an_ordinary_job_holds_no_secret_and_one_with_a_key_is_refused() {
    let mut b = brief();
    b.repo = Some("github.com/acme/app".into());
    b.files = vec!["src/lib.rs".into()];
    assert_eq!(Content::Brief(b.clone()).check(), Ok(()));
    b.not_to_touch = Some("-----BEGIN PRIVATE KEY-----".into());
    let why = Content::Brief(b.clone()).check().unwrap_err();
    assert!(why.contains("not sent"), "{why}");
    b.not_to_touch = None;
    b.goal = "x ".repeat(141);
    assert!(Content::Brief(b).check().is_err());
}
