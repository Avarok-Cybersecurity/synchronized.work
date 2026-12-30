#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The tool and the command name minutes; what is kept is those minutes.

mod support;

use serde_json::{Value, json};
use support::hands::*;

#[tokio::test(flavor = "multi_thread")]
async fn minutes_are_kept_as_they_were_named() {
    let w = pair("hand-min").await;
    let mut a = session(&w.mac, "claude").await;
    let named = job_with("dgx/bob", json!({"quiet_minutes": 7}));
    let before = sw_mcp::daemon::now_ms();
    let by_tool = a.tool("handoff_offer", named).await.unwrap();
    let args = [
        "hand", "--as", "claude", "offer", "--to", "dgx/bob", "--goal", "x",
    ];
    let more = ["--done-means", "y", "--answer-by-minutes", "30"];
    let (code, by_cli) = w.mac.cli(&[&args[..], &more[..]].concat()).await;
    assert_eq!(code, Some(0), "{by_cli}");
    let after = sw_mcp::daemon::now_ms();
    let due = |ms: u64| sw_mcp::hand::when::utc(ms + 30 * 60_000);
    for (made, quiet_s) in [(&by_tool, 7 * 60), (&by_cli, 20 * 60)] {
        let now: Value = seen(&w.mac, made["hand"].as_str().unwrap()).await;
        assert_eq!(now["brief"]["quiet_s"], json!(quiet_s), "{now}");
        let by = made["answer_by"].as_str().unwrap();
        assert!(by == due(before) || by == due(after), "{by}");
    }
}
