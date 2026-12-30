#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! A hand-off from the offer to the check, between the shipped daemons of two machines.

mod support;

use serde_json::json;
use support::hands::*;

/// Case 1: the offering agent is woken for what needs it, and for nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_is_offered_taken_finished_and_checked() {
    let w = pair("hand-job").await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let (mut at_mac, mut at_dgx) = (0, 0);
    // The other session waits for events when the offer comes.
    let shown = async { told_of(&w.dgx, "claude", &mut at_dgx, 30, "offered").await };
    let offered = async {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        offer(
            &mut a,
            job_with("dgx/claude", json!({"known": "it builds"})),
        )
        .await
    };
    let (shown, hand) = tokio::join!(shown, offered);
    assert_eq!(shown["kind"], json!("offer"));
    assert_eq!(shown["trust"], json!("self"));
    let frame = shown["frame"].as_str().unwrap();
    for part in [
        "count the tests",
        "it builds",
        "the number, with the command",
        "mac",
        "taken",
    ] {
        assert!(frame.contains(part), "{part}: {frame}");
    }

    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    told_of(&w.mac, "claude", &mut at_mac, 20, "taken").await;
    assert!(
        seen(&w.mac, &hand).await["arrived"]
            .as_str()
            .unwrap()
            .contains("at once"),
        "its receipt says who listens"
    );
    b.tool("handoff_say", say(&hand, "finished")).await.unwrap();
    let done = told_of(&w.mac, "claude", &mut at_mac, 20, "finished").await;
    assert!(done["frame"].as_str().unwrap().contains("412 passed"));
    a.tool("handoff_say", say(&hand, "checked")).await.unwrap();
    let there = stands(&w.dgx, &hand, "checked").await;
    let here = stands(&w.mac, &hand, "checked").await;
    assert_eq!(there["said"], here["said"], "both have the same");
    assert_eq!(told(&w.mac, "claude", &mut at_mac, 3).await, None);
    assert_eq!(told(&w.dgx, "claude", &mut at_dgx, 1).await, None);
    // None of it is a note that somebody would still have to acknowledge.
    for m in [&w.mac, &w.dgx] {
        let (_, inbox) = m.cli(&["pad", "inbox"]).await;
        assert_eq!(inbox["pending"], json!([]), "{inbox}");
    }
}

/// Case 3: an agent without a session of its own, on the same machine.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_looks_when_it_runs_takes_a_job_from_a_terminal() {
    let w = pair("hand-cli").await;
    let mut a = session(&w.mac, "claude").await;
    let bot = async |args: &[&str]| {
        let args = [&["hand", "--as", "grok-bot"], args].concat();
        let (code, v) = w.mac.cli(&args).await;
        assert_eq!(code, Some(0), "{v}");
        v
    };
    bot(&["list"]).await;
    let made = a.tool("handoff_offer", job("mac/grok-bot")).await.unwrap();
    let then = made["then"].as_str().unwrap();
    assert!(
        then.contains("looks when it runs") && then.contains("last looked at 20"),
        "{then}"
    );
    let hand = made["hand"].as_str().unwrap();
    let list = bot(&["list"]).await;
    assert_eq!(list["hand_offs"][0]["hand"], json!(hand));
    // This machine hands no work over to itself either, unless its person allows it.
    let taken = ["hand", "--as", "grok-bot", "say", hand, "taken"];
    let (code, why) = w.mac.cli(&taken).await;
    assert_eq!(code, Some(1), "{why}");
    w.mac.cli(&["pad", "trust-own-devices"]).await;
    bot(&["say", hand, "taken"]).await;
    bot(&["say", hand, "finished", "--seen", "`ls`: 3 files"]).await;
    let mut at = 0;
    told_of(&w.mac, "claude", &mut at, 5, "taken").await;
    told_of(&w.mac, "claude", &mut at, 5, "finished").await;
}

/// One side takes a job while it is offline, the other cancels it meanwhile: once they hear of
/// each other, they agree.
#[tokio::test(flavor = "multi_thread")]
async fn machines_out_of_touch_agree_again() {
    let w = pair("hand-apart").await;
    let (mut a, mut b) = (
        session(&w.mac, "claude").await,
        session(&w.dgx, "claude").await,
    );
    let hand = offer(&mut a, job("dgx/claude")).await;
    stands(&w.dgx, &hand, "offered").await;
    w.link.cut();
    b.tool("handoff_say", say(&hand, "taken")).await.unwrap();
    b.tool_until("device_list", json!({}), |v| v["online"] == json!(false))
        .await;
    a.tool("handoff_say", say(&hand, "cancelled"))
        .await
        .unwrap();
    assert_eq!(
        seen(&w.dgx, &hand).await["state"],
        json!("working"),
        "control: apart"
    );
    w.link.mend();
    stands(&w.dgx, &hand, "cancelled").await;
    let mut at = 0;
    told_of(&w.dgx, "claude", &mut at, 20, "cancelled").await;
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    let (here, there) = (seen(&w.mac, &hand).await, seen(&w.dgx, &hand).await);
    assert_eq!(
        (&here["state"], &here["said"]),
        (&there["state"], &there["said"])
    );
}
