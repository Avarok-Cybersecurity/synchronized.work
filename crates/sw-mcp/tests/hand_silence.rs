#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a hand-off's agents are told when somebody says nothing.

mod support;

use std::time::{Duration, Instant};

use serde_json::json;
use support::hands::*;
use support::pad_world::ask;
use sw_mcp::ipc::Request;

/// Case 2: an offer to an agent that does not run there.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_nobody_there_listens_for_is_said_at_once() {
    let w = pair("hand-none").await;
    let mut a = session(&w.mac, "claude").await;
    offer(&mut a, job("dgx/codex")).await;
    let mut at = 0;
    let got = told_of(&w.mac, "claude", &mut at, 10, "arrived").await;
    let frame = got["frame"].as_str().unwrap();
    assert!(
        frame.contains("nobody of the name codex runs there"),
        "{frame}"
    );
}

/// Case 4: a session that stopped working is told as quiet, though its program still renews its
/// name and its work and still waits for events; a tool call is a sign of life.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_took_a_job_and_stops_is_quiet_though_its_session_is_open() {
    let w = pair("hand-quiet").await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let hand = offer(&mut a, job_with("dgx/claude", json!({"quiet_minutes": 1}))).await;
    stands(&w.dgx, &hand, "offered").await;
    b.tool("work_announce", json!({"summary": "counting", "files": []}))
        .await
        .unwrap();
    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    let waiting = async {
        let mut at = 0;
        while told(&w.dgx, "claude", &mut at, 2).await.is_none() {}
        panic!("nothing is told to whoever took it");
    };
    let works = async {
        let mut at = 0;
        told_of(&w.mac, "claude", &mut at, 20, "arrived").await;
        told_of(&w.mac, "claude", &mut at, 20, "taken").await;
        tokio::time::sleep(Duration::from_secs(20)).await;
        b.tool("work_list", json!({})).await.unwrap();
        let last = Instant::now();
        let got = told_of(&w.mac, "claude", &mut at, 90, "quiet").await;
        let after = last.elapsed().as_secs();
        assert!((58..=80).contains(&after), "quiet for {after} s");
        assert!(
            got["frame"]
                .as_str()
                .unwrap()
                .contains("its session is still open")
        );
        assert_eq!(seen(&w.mac, &hand).await["state"], json!("working"));
        assert_eq!(told(&w.mac, "claude", &mut at, 5).await, None, "told once");
        // Work again, and quiet no more.
        b.tool("handoff_say", say(&hand, "finished")).await.unwrap();
        told_of(&w.mac, "claude", &mut at, 20, "finished").await;
        assert_eq!(seen(&w.mac, &hand).await["quiet"], json!(null));
    };
    tokio::select! { () = waiting => {}, () = works => {} }
}

/// Case 5: the other machine is gone after its agent took the job.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_gone_is_told_after_answer_by() {
    let mut w = pair("hand-lost").await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let brief = json!({"answer_by_minutes": 1});
    let hand = offer(&mut a, job_with("dgx/claude", brief.clone())).await;
    let offered = Instant::now();
    stands(&w.dgx, &hand, "offered").await;
    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    let mut at = 0;
    told_of(&w.mac, "claude", &mut at, 20, "arrived").await;
    told_of(&w.mac, "claude", &mut at, 20, "taken").await;
    w.dgx.stop().await;
    let got = told_of(&w.mac, "claude", &mut at, 90, "machine_does_not_answer").await;
    let after = offered.elapsed().as_secs();
    assert!((63..=90).contains(&after), "told after {after} s");
    assert!(
        got["frame"]
            .as_str()
            .unwrap()
            .contains("do not do it yourself")
    );
    let now = seen(&w.mac, &hand).await;
    assert_eq!(now["state"], json!("working"), "it is nobody else's");
    assert!(now["machine_does_not_answer_since"].is_string(), "{now}");
    // Back again, it answers what it was asked.
    w.dgx.start_again();
    let deadline = Instant::now() + Duration::from_secs(40);
    while seen(&w.mac, &hand).await["machine_does_not_answer_since"].is_string() {
        assert!(Instant::now() < deadline, "it never answered");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// The control of case 5: a machine that is there answers by itself, and nobody is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_there_answers_by_itself() {
    let w = pair("hand-there").await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let hand = offer(
        &mut a,
        job_with("dgx/claude", json!({"answer_by_minutes": 1})),
    )
    .await;
    stands(&w.dgx, &hand, "offered").await;
    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    let mut at = 0;
    told_of(&w.mac, "claude", &mut at, 20, "arrived").await;
    told_of(&w.mac, "claude", &mut at, 20, "taken").await;
    assert_eq!(told(&w.mac, "claude", &mut at, 75).await, None);
}

/// Tools of other servers are no calls to this one, but Claude Code's hook runs for each.
#[tokio::test(flavor = "multi_thread")]
async fn a_hook_that_runs_where_the_session_works_is_a_sign_of_life() {
    let w = pair("hand-hook").await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let hand = offer(&mut a, job_with("dgx/claude", json!({"quiet_minutes": 1}))).await;
    stands(&w.dgx, &hand, "offered").await;
    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    let mut at = 0;
    told_of(&w.mac, "claude", &mut at, 20, "arrived").await;
    told_of(&w.mac, "claude", &mut at, 20, "taken").await;
    tokio::time::sleep(Duration::from_secs(10)).await;
    let ran = sw_mcp::daemon::now_ms();
    let hook = Request::NextHookPrompt {
        cwd: w.dgx.checkout.to_str().unwrap().into(),
        interrupt_only: true,
    };
    ask(&w.dgx.home, hook, 5).await.unwrap();
    let got = told_of(&w.mac, "claude", &mut at, 90, "quiet").await;
    let since = got["hand_off"]["said"]["machine"]["since_ms"].as_u64();
    assert!(since.unwrap() >= ran, "{got}");
}
