#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `fixtures/app-session/shown.json`: what one `citadel.session` carries between the Citadel App
//! and the node for a project whose owner shows two checkouts (`sw-mcp project show`), for
//! another repository to play to the module in a browser. The App's own messages are the ones
//! recorded from the committed module; the node's are regenerated here and must be the committed
//! bytes (`SW_WRITE_FIXTURES=1` rewrites the file instead).

mod feed_support;
mod support;

use data_encoding::HEXLOWER;
use feed_support::*;
use serde_json::{Value, json};
use support::*;
use sw_client::live::ProjectState;
use sw_model::{EndpointKind, Lane, Visibility};
use sw_protocol::body::Audience;
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/app-session/shown.json"
);
const APP: u64 = 7000;
const CODE: &str = "K7M2Q9XW";
/// What the committed module sends, in order (`sw-app/0.2.0`, linked by `alice` on `node-7`).
const HELLO: &str = "a2010102a36c636c69656e745f6275696c646c73772d6170702f302e322e306d656e64706f696e745f6b696e64667669657765727070726f746f636f6c5f76657273696f6e01";
const REDEEM: &str = "a2011002a5626f706672656465656d64636f6465684b374d3251395857676e6f64655f6964666e6f64652d376a696e7374616c6c5f69646f696e73742d303132333435363738396f616374696e675f757365726e616d6565616c696365";
const SUBSCRIBE: &str =
    "a2010f02a3626f70697375627363726962656a70726f6a6563745f696461706c73696e63655f637572736f7200";

fn device(w: &mut World, p: Payload) -> Sent {
    w.send_as(Who::Alice, EndpointKind::Device, Audience::Node, p)
        .unwrap()
}

fn task(op: TaskOp, id: &str, title: &str, parent: Option<&str>) -> Payload {
    Payload::TaskWrite(TaskWrite {
        op,
        task_id: id.into(),
        fields: TaskFields {
            title: Some(title.into()),
            parent: parent.map(str::to_owned),
            visibility: parent.map(|_| Visibility::Members),
            ..TaskFields::EMPTY
        },
    })
}

fn report(w: &mut World, agent: &str, task: &str, lane: Lane, line: &str) -> Sent {
    let mut sent = device(
        w,
        Payload::StatusUpdate(StatusUpdate {
            agent_id: agent.into(),
            task_id: task.into(),
            lane,
            blockers: vec![],
            harness: "claudecode".into(),
        }),
    );
    let item = ProgressItem {
        at: NOW,
        kind: "progress".into(),
        body: line.into(),
    };
    sent.extend(device(
        w,
        Payload::ProgressEvent(ProgressEvent {
            agent_id: agent.into(),
            events: vec![item],
        }),
    ));
    sent
}

/// What the App received, as steps, folded into `state` on the way.
fn delivered(sent: &Sent, state: &mut ProjectState) -> Vec<Value> {
    let to_app = sent.iter().filter(|(cid, _)| *cid == APP);
    to_app
        .map(|(_, bytes)| {
            let message = SwMessage::from_bytes(bytes).unwrap();
            let what = match &message {
                SwMessage::Unsigned(Payload::PadReceipt(_)) => "receipt",
                SwMessage::Unsigned(Payload::Event(_)) => "event",
                other => panic!("the App got {other:?}"),
            };
            if what == "event" {
                state.fold(&message).unwrap();
            }
            json!({ "deliver": HEXLOWER.encode(bytes), "what": what })
        })
        .collect()
}

fn lines(state: &ProjectState) -> Vec<String> {
    let lines = state.agents.values().filter_map(|a| a.last_line.clone());
    lines.collect()
}

fn record() -> Value {
    let mut w = project();
    alice(&mut w, task(TaskOp::Update, "p", "Sample board", None));
    let gone = TaskWrite {
        op: TaskOp::Delete,
        task_id: "t".into(),
        fields: TaskFields::EMPTY,
    };
    alice(&mut w, Payload::TaskWrite(gone));
    device(
        &mut w,
        task(TaskOp::Create, "s1", "Sample website", Some("p")),
    );
    device(
        &mut w,
        task(TaskOp::Create, "s2", "Sample library", Some("p")),
    );
    let three = "3 of 7 done (42%) · last active 09:40 UTC";
    report(&mut w, "laptop-s1", "s1", Lane::Running, three);
    let two = "2 of 2 done (100%) · last active 09:15 UTC";
    report(&mut w, "build-box-s2", "s2", Lane::Done, two);
    mint(&mut w, CODE);
    w.node.connected(APP, NOW);

    let mut state = ProjectState::new("p");
    let mut steps = Vec::new();
    for (what, sent) in [
        ("hello", HELLO),
        ("redeem", REDEEM),
        ("hello", HELLO),
        ("subscribe", SUBSCRIBE),
    ] {
        steps.push(json!({ "expect": sent, "what": what }));
        let bytes = HEXLOWER.decode(sent.as_bytes()).unwrap();
        let effects = w.node.received(APP, &bytes, NOW).unwrap();
        let sent = w.apply(effects);
        steps.extend(delivered(&sent, &mut state));
    }
    let before = lines(&state);
    let four = "4 of 7 done (57%) · last active 09:45 UTC";
    let sent = report(&mut w, "laptop-s1", "s1", Lane::Running, four);
    let tail = delivered(&sent, &mut state);
    json!({
        "about": "A project whose owner shows two checkouts: the App links, catches up, and `tail` moves one of the counts. The App's messages are the committed module's; the node's are the real node core's.",
        "generated_by": "sw-node/tests/node_shown_session.rs",
        "context": { "acting_username": "alice", "app_id": "work.synchronized.app",
            "client_build": "sw-app/0.2.0", "install_id": "inst-0123456789",
            "node_id": "node-7", "server": "synchronized.work" },
        "link_code": CODE,
        "session": { "cid": APP.to_string() },
        "steps": steps,
        "tail": tail,
        "expected": { "project_name": "Sample board", "lines_after_catch_up": before,
            "lines_after_tail": lines(&state) },
    })
}

#[test]
fn the_app_follows_shown_checkouts_live_through_this_node() {
    let now = record();
    assert_eq!(
        now["expected"]["lines_after_catch_up"][1],
        json!("3 of 7 done (42%) · last active 09:40 UTC")
    );
    assert_eq!(
        now["expected"]["lines_after_tail"],
        json!([
            "2 of 2 done (100%) · last active 09:15 UTC",
            "4 of 7 done (57%) · last active 09:45 UTC"
        ])
    );
    let text = format!("{}\n", serde_json::to_string_pretty(&now).unwrap());
    if std::env::var_os("SW_WRITE_FIXTURES").is_some_and(|v| v == "1") {
        std::fs::write(PATH, &text).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(PATH).unwrap_or_else(|e| panic!("{PATH}: {e}"));
    assert_eq!(committed, text, "regenerate with SW_WRITE_FIXTURES=1");
}
