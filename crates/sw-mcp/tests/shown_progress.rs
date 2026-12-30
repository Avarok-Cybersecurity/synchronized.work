#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `sw-mcp project show` through the shipped binary and the production node: the owner's other
//! machine follows the counts live, nothing else becomes readable until summaries are asked for,
//! an account outside the project gets nothing, and `hide` deletes it.

mod support;

use serde_json::{Value, json};
use support::mcp::Mcp;
use support::pad_world::{MemStore, person, start_node};
use support::world::Machine;

/// The daemon's one line about the checkout shown as `task`, on a machine that follows it.
fn line(v: &Value) -> Option<&str> {
    let agents = v["agents"].as_object()?;
    let shown = agents.iter().find(|(id, _)| id.starts_with("mac-"))?.1;
    shown["progress"].as_array()?.last()?["text"].as_str()
}

fn lane(v: &Value) -> Option<&str> {
    let agents = v["agents"].as_object()?;
    let shown = agents.iter().find(|(id, _)| id.starts_with("mac-"))?.1;
    shown["lane"].as_str()
}

/// Runs it, again while the daemon has only just started: not listening, or not connected yet.
async fn cli(machine: &Machine, args: Vec<String>) -> (Option<i32>, Value) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    for _ in 0..60 {
        let (code, said) = machine.cli(&args).await;
        let text = said.to_string();
        let starting = ["try again shortly", "is not running"];
        if code == Some(0) || !starting.iter().any(|s| text.contains(s)) {
            return (code, said);
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    panic!("the daemon never connected");
}

async fn follow(agent: &mut Mcp, project: &str) {
    let attach = json!({ "project": project, "task": project });
    agent.tool_until("attach", attach, |_| true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shown_checkout_is_followed_live_and_says_no_more_than_it_was_told_to() {
    let store = MemStore::default();
    let (port, _core) = start_node(store.clone());
    let readable = |what: &str| {
        let kept = store.0.lock().unwrap();
        let holds = |v: &Vec<u8>| String::from_utf8_lossy(v).contains(what);
        kept.values().any(holds)
    };
    let (me, _) = person(0xA5);
    let (other, _) = person(0xB6);
    let mut mac = Machine::start("shown", "mac", &me, port, "feat/hidden").await;
    let linux = Machine::start("shown", "linux", &me, port, "main").await;
    let stranger = Machine::start("shown", "stranger", &other, port, "main").await;
    let mut a = mac.agent().await;
    let named = json!({ "name": "hidden project" });
    let made = a.tool_until("project_create", named, |_| true).await;
    let project = made["project"].as_str().unwrap().to_owned();
    let mut b = linux.agent().await;
    follow(&mut b, &project).await;
    let mut s = stranger.agent().await;
    follow(&mut s, &project).await;

    let work = json!({"summary": "hidden summary", "files": ["src/hidden.rs"]});
    a.tool("work_announce", work.clone()).await.unwrap();
    let checkout = mac.checkout.to_str().unwrap().to_owned();
    let show = |more: &[&'static str]| {
        let mut args = vec!["project", "show", &project, "--as", "Sample board item"];
        args.extend(["--path", &checkout, "--yes"]);
        args.extend(more);
        args.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let (code, said) = cli(&mac, show(&[])).await;
    assert_eq!(code, Some(0), "{said}");
    assert!(said["publishes"].to_string().contains("Sample board item"));
    assert!(!said["publishes"].to_string().contains("summary"));

    a.tool("work_progress", json!({"done": 3, "total": 7}))
        .await
        .unwrap();
    let of = json!({ "project": project });
    let counted = |v: &Value| {
        let bare = |l: &str| l.starts_with("3 of 7 done (42%) · last") && l.ends_with(" UTC");
        line(v).is_some_and(bare)
    };
    let seen = b.tool_until("project_status", of.clone(), counted).await;
    assert_eq!(lane(&seen), Some("running"));
    let titles = seen["tasks"].to_string();
    assert!(titles.contains("Sample board item"), "{titles}");
    assert!(!seen.to_string().contains("hidden"), "{seen}");
    assert!(readable("Sample board item"), "control: this is readable");
    assert!(!readable("hidden"), "and nothing else is");

    // Someone signed in, but not in the project, who asked to follow it all along.
    let nothing = s.tool("project_status", of.clone()).await.unwrap();
    assert!(
        !nothing.to_string().contains("Sample") && !nothing.to_string().contains("mac-"),
        "{nothing}"
    );

    // Summaries: only when asked for, and gone from the node when no longer.
    let (code, said) = cli(&mac, show(&["--with-summaries"])).await;
    assert_eq!(code, Some(0), "{said}");
    let told = |v: &Value| line(v).is_some_and(|l| l.contains("hidden summary [feat/hidden]"));
    b.tool_until("project_status", of.clone(), told).await;
    // Also by a daemon that has just started and heard of no work yet.
    mac.restart().await;
    let (code, said) = cli(&mac, show(&[])).await;
    assert_eq!(code, Some(0), "{said}");
    let bare = |v: &Value| line(v) == Some("no activity yet") && lane(v) == Some("waiting");
    b.tool_until("project_status", of.clone(), bare).await;
    assert!(!readable("hidden"));

    a.tool("work_announce", work).await.unwrap();
    a.tool("work_progress", json!({"done": 7, "total": 7}))
        .await
        .unwrap();
    a.tool("work_release", json!({})).await.unwrap();
    let done = |v: &Value| lane(v) == Some("done");
    b.tool_until("project_status", of.clone(), done).await;

    let hide = ["project", "hide", &project, "--path", &checkout, "--yes"];
    let (code, said) = mac.cli(&hide).await;
    assert_eq!(code, Some(0), "{said}");
    let gone = |v: &Value| !v["tasks"].to_string().contains("Sample board item");
    b.tool_until("project_status", of, gone).await;
    assert!(!readable("Sample board item") && !readable("7 of 7 done"));
    let (_, list) = mac.cli(&["project", "show"]).await;
    assert_eq!(list["shown"], json!([]));
}
