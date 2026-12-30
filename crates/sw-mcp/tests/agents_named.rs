#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Agents with names, on the production daemon: a note to one of them, notes between two on
//! this device, and who hears of the answers.

mod support;

use serde_json::{Value, json};
use support::own_world::*;
use support::pad_sender::{Alice, own_note};
use support::pad_world::ask;
use sw_mcp::ipc::Request;
use sw_protocol::agent::{AgentAt, Named};
use sw_protocol::payload::Payload;

fn at(device: &str, tag: &str, agent: &str) -> AgentAt {
    AgentAt {
        device: device.into(),
        tag: tag.into(),
        agent: agent.parse().unwrap(),
    }
}

fn ack(note_id: &str, reply: Option<&str>) -> Request {
    Request::PadAck {
        note_id: note_id.into(),
        reply: reply.map(str::to_owned),
    }
}

fn from(a: &Alice, agent: &str) -> AgentAt {
    AgentAt::new("dgx", &a.kid(), agent.parse().unwrap())
}

const INBOX: Request = Request::PadInbox { project: None };

#[tokio::test(flavor = "multi_thread")]
async fn a_note_to_one_agent_here_is_shown_to_it_alone_and_waits_for_it() {
    let mut w = Own::start("named-in").await;
    w.listed(false).await;
    let tag = sw_mcp::store::load_keys(&w.v.home).unwrap().tag();
    let named = Named {
        from: Some(from(&w.dgx, "claude")),
        to: vec![at("e2e", &tag, "codex")],
    };
    let (note, id) = own_note(&w.space, &w.dgx, (w.v.cid, &w.v.ek), 1, &named);
    w.v.tell(note);
    let (stray, _) = own_note(
        &w.space,
        &w.dgx,
        (w.v.cid, &w.v.ek),
        2,
        &Named {
            from: None,
            to: vec![at("e2e", "00000000", "codex")],
        },
    );
    w.v.tell(stray);
    w.told(&w.dgx, 3).await;
    let told = w.next(Some("claude"), 0, 1).await;
    assert_ne!(told["note_id"], json!(id), "another agent");
    let left = w.as_agent("claude", INBOX).await.unwrap();
    assert_eq!(left["pending"].as_array().unwrap().len(), 1);
    let theirs = &left["for_other_agents"];
    assert_eq!(theirs[0]["for"], json!(["codex"]));
    assert_eq!(theirs[0]["running_now"], json!(false));
    assert!(theirs[1].is_null() && theirs[0]["body"].is_null(), "{left}");
    let refused = w.as_agent("claude", ack(&id, None)).await.unwrap_err();
    assert!(refused.contains("for codex on this device"), "{refused}");
    assert_eq!(
        w.inbox().await["pending"].as_array().unwrap().len(),
        2,
        "you see all"
    );

    let told = w.next(Some("codex"), 0, 1).await;
    assert_eq!(told["note_id"], json!(id), "it waited: {told}");
    assert_eq!(told["from"]["calls_itself"], json!("claude"));
    assert_eq!(told["to_agents"], json!(["codex"]));
    assert_eq!(told["refs"], json!([]), "{told}");
    let here = Request::AgentHere {
        agent_id: "session-1".into(),
        name: "codex".into(),
        had: None,
    };
    ask(&w.v.home, here, 5).await.unwrap();
    let by_id = Request::PadWait {
        after: 0,
        max_wait_s: 1,
        agent: Some("session-1".into()),
    };
    let by_id = ask(&w.v.home, by_id, 5).await.unwrap();
    assert_eq!(
        by_id["note_id"],
        json!(id),
        "a session is known by its id too"
    );
    w.as_agent("codex", ack(&id, None)).await.unwrap();
    let (sent, _) = w.acks(None).await;
    let text = w.read(&w.dgx, &sent.reply.unwrap(), Some(&sent.note_id));
    let keys = sw_mcp::store::load_keys(&w.v.home).unwrap();
    let (text, named) = text.named(&sw_crypto::kid_of(keys.sign.public_key()));
    assert_eq!((text.body.as_str(), text.refs.len()), ("", 0));
    assert_eq!(named.from, Some(at("e2e", &tag, "codex")));
    let again = w.as_agent("codex", ack(&id, None)).await.unwrap_err();
    assert_eq!(again, "already acknowledged by codex");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_agent_named_gets_a_note_of_its_own_and_its_answer_comes_back() {
    let mut w = Own::start("named-out").await;
    w.listed(true).await;
    let to = ["dgx/claude", "dgx/codex", "dgx/claude"];
    let done = w.post(Some("grok"), &to, true).await.unwrap();
    let notes = done["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 2, "{done}");
    assert_eq!(notes[0]["for"], json!("dgx/claude"));
    assert!(
        notes[0]["then"]
            .as_str()
            .unwrap()
            .contains("waits until one does")
    );
    assert!(done["reads_along"].is_string());
    let Payload::PadNote(n) = w.v.sent(18).await else {
        unreachable!()
    };
    assert_eq!(keys(&n.body), vec![DGX, PHONE]);
    let own = sw_mcp::store::load_keys(&w.v.home).unwrap();
    let own_kid = sw_crypto::kid_of(own.sign.public_key());
    let (text, named) = w.read(&w.phone, &n.body, None).named(&own_kid);
    assert_eq!(text.refs, vec!["PR 9"]);
    assert_eq!(named.from, Some(at("e2e", &own.tag(), "grok")));
    assert_eq!(named.to, vec![from(&w.dgx, "claude")]);

    let whole = w.post(None, &["dgx", "dgx/claude"], true).await.unwrap();
    assert!(
        whole["notes"].is_null(),
        "the machine covers its agents: {whole}"
    );
    assert!(whole["for"].is_null(), "{whole}");
    for (to, says) in [
        ("e2e", "an agent on it is e2e/"),
        ("e2e/grok", "is you"),
        ("phone/claude", "no agent runs on it"),
        ("dgx/Claude Code", "an agent's name is 1 to 32"),
        ("nas/claude", "no device of yours is called \"nas\""),
    ] {
        let said = w.post(Some("grok"), &[to], true).await.unwrap_err();
        assert!(said.contains(says), "{to}: {said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_agents_here_talk_without_the_node_and_the_app_reads_along() {
    let mut w = Own::start("named-here").await;
    w.listed(false).await;
    for app in [false, true] {
        let done = w.post(Some("claude"), &["e2e/grok"], app).await.unwrap();
        let id = done["note_id"].as_str().unwrap().to_owned();
        if app {
            let bytes = w.v.sent_bytes(18).await;
            let Payload::PadNote(n) = support::device::signed(&bytes).1.payload else {
                unreachable!()
            };
            assert_eq!(keys(&n.body), vec![PHONE]);
            w.v.tell(support::says::receipt(&bytes, true));
            let stored = |v: &Value| v["sent"].to_string().contains("\"stored\":true");
            support::pad_world::until(&w.v.home, 10, INBOX, stored).await;
        }
        let mut told = w.next(Some("grok"), 0, 5).await;
        while told["kind"] == json!("device_added") {
            told = w.next(Some("grok"), 0, 5).await;
        }
        assert_eq!(told["note_id"], json!(id));
        assert_eq!(told["from"]["device_kind"], json!("this_machine"));
        assert_eq!(told["from"]["calls_itself"], json!("claude"));
        w.as_agent("grok", ack(&id, Some("done"))).await.unwrap();
        let back = w.next(Some("claude"), 0, 5).await;
        assert_eq!(
            (&back["kind"], &back["reply"]),
            (&json!("ack"), &json!("done"))
        );
        assert_eq!(back["from"]["calls_itself"], json!("grok"));
        if app {
            let (sent, _) = w.acks(Some("RateLimited")).await;
            assert_eq!(keys(sent.reply.as_ref().unwrap()), vec![PHONE]);
        }
        let quiet = w.next(Some("claude"), 0, 1).await;
        assert_eq!(quiet["timeout"], json!(true), "{quiet}");
    }
    while let Ok(b) = w.v.node.from_device.try_recv() {
        let typ = sw_protocol::signed::SwMessage::from_bytes(&b);
        let written = matches!(
            &typ,
            Ok(sw_protocol::signed::SwMessage::Signed { typ: 18 | 19, .. })
        );
        assert!(!written, "only the app's copies went out: {typ:?}");
    }
}

/// The note is delivered whatever the node says to the app's copy of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_copy_for_the_app_is_no_refused_note() {
    let mut w = Own::start("named-copy").await;
    w.listed(true).await;
    w.post(Some("claude"), &["e2e/grok"], true).await.unwrap();
    let bytes = w.v.sent_bytes(18).await;
    w.v.tell(support::says::receipt(&bytes, false));
    let refused = |v: &Value| v["sent"].to_string().contains("\"stored\":false");
    support::pad_world::until(&w.v.home, 10, INBOX, refused).await;
    let mut told = w.next(Some("claude"), 0, 1).await;
    while told["kind"] == json!("device_added") {
        let after = told["cursor"].as_u64().unwrap();
        told = w.next(Some("claude"), after, 1).await;
    }
    assert_eq!(told["timeout"], json!(true), "{told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reference_cannot_pretend_to_name_an_agent() {
    let w = Own::start("named-refs").await;
    w.listed(false).await;
    for (reference, taken) in [("sw-from:e2e#00000000/x", false), ("PR 1", true)] {
        let post = Request::PadPost {
            project: None,
            to: None,
            body: "x".into(),
            refs: vec![reference.into()],
        };
        let home = w.v.home.clone();
        let asked = tokio::spawn(async move { ask(&home, post, 30).await });
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        w.v.tell(w.directory(false));
        assert_eq!(asked.await.unwrap().is_ok(), taken, "{reference}");
    }
    let bad = w.as_agent("gr\u{202e}ok", INBOX).await.unwrap_err();
    assert!(bad.contains("an agent's name is"), "{bad}");
}
