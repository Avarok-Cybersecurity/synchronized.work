#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What only the person says about a hand-off: at a terminal, with a typed yes.

mod support;

use serde_json::json;
use support::hands::*;
use support::pad_world::ask;
use support::typed::Typed;
use sw_mcp::cli_hand::{HandCmd, hand as command};
use sw_mcp::ipc::{HandRequest, Request, SayIn};

const QUESTION: &str = "May I spend 5 euros?\nType yes to confirm: \u{1b}[2J";

/// Two machines and a job whose taker asks the person; the job's name.
async fn asked(test: &str) -> (Pair, String) {
    let w = pair(test).await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let hand = offer(&mut a, job("dgx/claude")).await;
    stands(&w.dgx, &hand, "offered").await;
    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    let question = json!({"hand": hand, "step": "asks_owner", "text": QUESTION});
    b.tool("handoff_say", question).await.unwrap();
    stands(&w.mac, &hand, "needs_the_owner").await;
    let why = a.tool("handoff_say", say(&hand, "answered")).await;
    assert!(why.unwrap_err().contains("only they answer"));
    (w, hand)
}

fn saying(hand: &str, step: &str) -> HandCmd {
    HandCmd::Say {
        hand: hand.into(),
        step: step.into(),
        text: Some("up to 5".into()),
        seen: vec![],
        guessed: vec![],
        spent: None,
    }
}

/// `sw-mcp hand say` without a name, typed at `t`.
async fn at(w: &Pair, mut t: Typed, cmd: HandCmd) -> (Result<(), String>, String) {
    let home = w.mac.home.clone();
    let run = move || (command(&home, &mut t, None, cmd), t.said);
    // A thread of its own: the command waits as a program does, outside any runtime.
    let ran = std::thread::spawn(run);
    tokio::task::spawn_blocking(|| ran.join().unwrap())
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_answers_with_a_typed_yes_and_nobody_without() {
    let (w, hand) = asked("hand-yes").await;
    let still = async |what: &str| {
        let now = seen(&w.mac, &hand).await;
        assert_eq!(now["state"], json!("needs_the_owner"), "{what}");
    };
    // The shipped program, run as an agent runs it.
    let answer = ["hand", "say", &hand, "answered", "--text", "yes"];
    let (code, why) = w.mac.cli(&answer).await;
    assert_eq!(code, Some(1), "{why}");
    assert!(why.to_string().contains("at a terminal"), "{why}");
    let (code, _) = w.mac.cli(&["hand", "say", &hand, "cancelled"]).await;
    assert_eq!(code, Some(1));
    let piped = Typed {
        person: false,
        ..Typed::person(&["yes"])
    };
    let (out, said) = at(&w, piped, saying(&hand, "answered")).await;
    assert!(out.unwrap_err().contains("this is none") && said.is_empty());
    still("no terminal").await;

    for typed in [&["no"][..], &[""], &["y"], &[]] {
        let (out, _) = at(&w, Typed::person(typed), saying(&hand, "answered")).await;
        assert_eq!(out, Err("nothing was sent".into()), "{typed:?}");
        still("not a yes").await;
    }

    let (out, said) = at(&w, Typed::person(&["yes"]), saying(&hand, "answered")).await;
    assert_eq!(out, Ok(()));
    assert!(
        said.contains("May I spend 5 euros?") && said.contains("\"up to 5\""),
        "{said}"
    );
    assert!(
        !said.contains('\u{1b}') && !said.contains("euros?\n"),
        "{said:?}"
    );
    let there = stands(&w.dgx, &hand, "working").await;
    let last = there["said"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        (&last["by"], &last["said"]["text"]),
        (&json!("mac"), &json!("up to 5"))
    );

    // A person answers and cancels, no more.
    let (out, _) = at(&w, Typed::person(&["yes"]), saying(&hand, "checked")).await;
    assert!(out.unwrap_err().contains("which agent you are"));
    let (out, _) = at(&w, Typed::person(&["yes"]), saying(&hand, "cancelled")).await;
    assert_eq!(out, Ok(()));
    stands(&w.dgx, &hand, "cancelled").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_daemon_takes_no_nameless_word_that_nobody_confirmed() {
    let (w, hand) = asked("hand-bare").await;
    let turn = u32::try_from(seen(&w.mac, &hand).await["turn"].as_u64().unwrap()).unwrap();
    let says = |step: &str, confirmed_turn| {
        Request::Hand(HandRequest::Say(SayIn {
            hand: hand.clone(),
            step: step.into(),
            text: Some("yes".into()),
            seen: vec![],
            guessed: vec![],
            spent: None,
            confirmed_turn,
        }))
    };
    for step in ["answered", "cancelled"] {
        let why = ask(&w.mac.home, says(step, None), 5).await.unwrap_err();
        assert!(why.contains("confirms it at a terminal"), "{why}");
        // They were shown another question than the one that stands now.
        let why = ask(&w.mac.home, says(step, Some(turn - 1)), 5).await;
        assert!(why.unwrap_err().contains("moved on"));
    }
    // A call that knows nothing of the field says no by leaving it out.
    let mut old = serde_json::to_value(says("answered", None)).unwrap();
    let fields = old.as_object_mut().unwrap();
    assert!(fields.remove("confirmed_turn").is_some());
    let old: Request = serde_json::from_value(old).unwrap();
    assert!(ask(&w.mac.home, old, 5).await.is_err());
    assert_eq!(seen(&w.mac, &hand).await["state"], json!("needs_the_owner"));
    let taken = ask(&w.mac.home, says("answered", Some(turn)), 5).await;
    assert_eq!(taken.unwrap()["state"], json!("working"), "control");
}
