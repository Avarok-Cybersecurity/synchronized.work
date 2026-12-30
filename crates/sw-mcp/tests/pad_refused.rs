#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! A note the node refuses, on the production daemon: the agent that only looks is told as
//! much as the one that waits.

mod support;

use serde_json::json;
use support::own_world::*;
use support::says::receipt_saying;

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_whose_note_came_too_soon_is_told_to_wait_and_how_long() {
    let mut w = Own::start("too-soon").await;
    w.listed(false).await;
    let wait = "Wait 60 seconds, then send it once more";
    w.post(Some("claude"), &["dgx"], false).await.unwrap();
    let bytes = w.v.sent_bytes(18).await;
    assert!(w.inbox().await["sent"][0]["refused"].is_null(), "control");
    w.v.tell(receipt_saying(&bytes, Some("RateLimited")));
    let told = w.woken(|v| v["kind"] == json!("refused")).await;
    assert!(told["frame"].as_str().unwrap().contains(wait), "{told}");
    let sent = &w.inbox().await["sent"][0];
    assert_eq!(sent["stored"], json!(false));
    assert!(sent["refused"].as_str().unwrap().contains(wait), "{sent}");
}
