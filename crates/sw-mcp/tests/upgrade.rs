#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The released 0.2.0 client with this node, then upgraded in place.
mod support;
use serde_json::json;
use support::device::config_text;
use support::mcp::Mcp;
use support::pad_world::*;
use support::world::*;
use sw_mcp::ipc::Request;
use tokio::process::Command;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs SW_OLD, the released client"]
async fn old_client_new_node_then_upgrade() {
    let old = std::env::var("SW_OLD").unwrap();
    let store = MemStore::default();
    let (alice, aid) = person(0xA1);
    let (bob, bid) = person(0xB2);
    project(&store, &aid, &[&bid]);
    let (port, core) = start_node(store.clone());
    let ha = home_named("up-a", "alice-mac", &alice).await;
    std::fs::write(ha.config(), config_text(port, "alice-mac")).unwrap();
    let run = |args: &[&str]| {
        let mut c = Command::new(&old);
        c.arg("--home").arg(ha.root()).args(args).kill_on_drop(true);
        c
    };
    let mut d = run(&["daemon"]).spawn().unwrap();
    let mut hb = Machine::start("up", "bob-pc", &bob, port, "main").await;
    let known = json!({"projects": {"p": {"name": "Acme", "role": "member", "owner": aid.as_str(), "at": 1}}});
    sw_mcp::home::write_private(&hb.home.projects(), known.to_string().as_bytes()).unwrap();
    hb.restart().await;
    let mut b = hb.agent().await;
    until(
        &ha,
        120,
        Request::PadPolicy {
            project: "p".into(),
            retention_hours: 24,
        },
        |_| true,
    )
    .await;
    b.tool_until(
        "scratchpad_post",
        json!({"project":"p","body":"to old"}),
        |_| true,
    )
    .await;
    let out = run(&["pad", "wait", "--after", "0", "--timeout-s", "60"])
        .output()
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["body"], json!("to old"));
    let ack = run(&[
        "pad",
        "ack",
        v["note_id"].as_str().unwrap(),
        "--reply",
        "from old",
    ])
    .output()
    .await
    .unwrap();
    assert!(ack.status.success());
    assert_eq!(hb.woken(None, 0, "ack").await["reply"], json!("from old"));
    let post = Request::PadPost {
        project: Some("p".into()),
        to: None,
        body: "old owner to bob".into(),
        refs: vec![],
    };
    until(&ha, 60, post, |_| true).await;
    b.tool_until("scratchpad_inbox", json!({}), |v| {
        v.to_string().contains("old owner to bob")
    })
    .await;
    let cid = core.lock().unwrap().directory().endpoints_of(&aid);
    assert_eq!(cid.len(), 1);
    // One unread note, received by the old client, must survive the upgrade.
    b.tool(
        "scratchpad_post",
        json!({"project":"p","body":"unread before upgrade"}),
    )
    .await
    .unwrap();
    until(&ha, 60, Request::PadInbox { project: None }, |v| {
        v.to_string().contains("unread before")
    })
    .await;
    d.kill().await.unwrap();
    let known = json!({"projects": {"p": {"name": "Acme", "role": "owner", "owner": aid.as_str(), "at": 1}}});
    sw_mcp::home::write_private(&ha.projects(), known.to_string().as_bytes()).unwrap();
    let mut d2 = support::mcp::sw(ha.root(), &["daemon"]).spawn().unwrap();
    let mut a = Mcp::start(ha.root(), &hb.checkout, false).await.0;
    a.tool_until("device_list", json!({}), |v| devices(v) == 1)
        .await;
    assert_eq!(
        core.lock().unwrap().directory().endpoints_of(&aid),
        cid,
        "same account"
    );
    let kept = a.tool("scratchpad_inbox", json!({})).await.unwrap();
    assert!(kept.to_string().contains("unread before upgrade"), "{kept}");
    b.tool("scratchpad_post", json!({"project":"p","body":"to new"}))
        .await
        .unwrap();
    a.tool_until("scratchpad_inbox", json!({}), |v| {
        v.to_string().contains("to new")
    })
    .await;
    // The upgraded owner confirms Bob, then writes to him.
    let refused = a
        .tool("scratchpad_post", json!({"project":"p","body":"x"}))
        .await;
    assert!(refused.is_err());
    let (code, out) = support::mcp::run(
        ha.root(),
        &["project", "members", "p", "--confirm", bid.as_str()],
    )
    .await;
    assert_eq!(code, Some(0), "{out}");
    a.tool_until(
        "scratchpad_post",
        json!({"project":"p","body":"owner upgraded"}),
        |_| true,
    )
    .await;
    b.tool_until("scratchpad_inbox", json!({}), |v| {
        v.to_string().contains("owner upgraded")
    })
    .await;
    d2.kill().await.unwrap();
}
