#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Agents of different makers on one machine, through the shipped binary over MCP: each goes by
//! what its client calls itself or by `serve --as`, and they write to each other.

mod support;

use serde_json::json;
use support::mcp::{Mcp, run, sw};
use support::own_world::Own;

async fn device_listed(
    w: &Own,
    m: &mut Mcp,
    tool: &str,
    args: serde_json::Value,
) -> serde_json::Value {
    let answer = m.tool(tool, args);
    tokio::pin!(answer);
    loop {
        tokio::select! {
            done = &mut answer => return done.unwrap(),
            () = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                w.v.tell(w.directory(false));
            }
        }
    }
}

/// The shipped binary reads its own copy of what the daemon runs with.
async fn world(tag: &str) -> Own {
    let w = Own::start(tag).await;
    let text = support::device::config_text(w.v.node.ws_port, "e2e");
    std::fs::write(w.v.home.config(), text).unwrap();
    w.listed(false).await;
    w
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_go_by_their_clients_name_and_write_to_each_other() {
    let w = world("mcp-names").await;
    let home = w.v.home.root().to_path_buf();
    let start = async |client: &str, args: &[&str]| {
        let mut m = Mcp::start_as(&home, &home, client, args).await.0;
        let inbox = m.tool("scratchpad_inbox", json!({})).await.unwrap();
        (m, inbox["you_are"].as_str().unwrap().to_owned())
    };
    let (mut claude, name) = start("claude-code", &["--channel"]).await;
    assert_eq!(name, "claude");
    let (second, name) = start("claude-code", &[]).await;
    assert_eq!(name, "claude-2");
    let (_, name) = start("\u{202e}Evil/../\n", &[]).await;
    assert_eq!(name, "evil");
    let (mut grok, name) = start("some-client", &["--as", "grok"]).await;
    assert_eq!(name, "grok");
    let list = grok.tool("device_list", json!({})).await.unwrap();
    let here = list["agents_here"].to_string();
    assert!(
        here.contains("\"claude\",\"claude-2\"") && here.contains("\"grok\""),
        "{here}"
    );

    let post = json!({ "to": ["e2e/claude"], "body": "shall I take the tests?" });
    let done = device_listed(&w, &mut grok, "scratchpad_post", post).await;
    assert_eq!(done["you_are"], json!("grok"));
    assert!(
        done["then"]
            .as_str()
            .unwrap()
            .contains("runs on this device now"),
        "{done}"
    );
    let is_note = |m: &serde_json::Value| m["params"]["meta"]["kind"] == json!("note");
    let pushed = claude.until(20, is_note).await;
    let frame = pushed["params"]["content"].as_str().unwrap();
    assert!(
        frame.contains("an agent that calls itself \"grok\""),
        "{frame}"
    );
    assert!(frame.contains("shall I take the tests?"), "{frame}");
    let ack = json!({ "note_id": done["note_id"], "reply": "yes" });
    claude.tool("scratchpad_ack", ack).await.unwrap();
    let heard = grok
        .tool_until(
            "scratchpad_wait",
            json!({ "after": 0, "max_wait_s": 5 }),
            |v| v["kind"] == json!("ack"),
        )
        .await;
    assert_eq!(heard["reply"], json!("yes"));
    assert_eq!(heard["from"]["calls_itself"], json!("claude"));

    // A session that ends gives its name back.
    drop(second.child.stdin);
    let gone = |v: &serde_json::Value| !v["agents_here"].to_string().contains("claude-2");
    grok.tool_until("device_list", json!({}), gone).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_reads_and_answers_as_an_agent_too() {
    let w = world("cli-names").await;
    let home = w.v.home.root().to_path_buf();
    let mut asked = sw(
        &home,
        &["pad", "post", "hello", "--to", "e2e/bot", "--as", "claude"],
    );
    let asked = asked.stdout(std::process::Stdio::piped()).spawn().unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    w.v.tell(w.directory(false));
    let out = asked.wait_with_output().await.unwrap();
    let done: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = done["note_id"].as_str().unwrap();
    let wait = ["pad", "wait", "--after", "0", "--timeout-s", "5"];
    let mut seen = run(&home, &[&wait[..], &["--as", "bot"]].concat()).await.1;
    if seen["kind"] == json!("device_added") {
        seen = run(&home, &[&wait[..], &["--as", "bot"]].concat()).await.1;
    }
    assert_eq!(seen["note_id"], json!(id));
    let (code, said) = run(&home, &["pad", "ack", id, "--as", "grok"]).await;
    assert!(
        code != Some(0) && said.to_string().contains("for bot"),
        "{said}"
    );
    let (code, said) = run(&home, &["pad", "ack", id, "--as", "bot"]).await;
    assert_eq!(code, Some(0), "{said}");
    let bad = sw(&home, &["serve", "--as", "Grok Bot"])
        .output()
        .await
        .unwrap();
    let said = String::from_utf8(bad.stderr).unwrap();
    assert!(!bad.status.success() && said.contains("a-z, 0-9"), "{said}");
}
