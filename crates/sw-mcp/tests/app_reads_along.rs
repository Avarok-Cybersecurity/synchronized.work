#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The person's app among their devices, as a machine treats it: it gets a copy of notes and
//! answers, nothing waits for it, and what it writes is never a hand-off. The daemon is the
//! production one.

mod support;

use serde_json::json;
use support::own_world::*;
use support::pad_world::ask;
use sw_mcp::ipc::Request;
use sw_model::work::Work;
use sw_protocol::pad::{Recipient, seal_work};
use sw_protocol::payload::{Payload, WorkBoard, WorkItem, WorkText};
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;

#[tokio::test(flavor = "multi_thread")]
async fn a_note_to_one_machine_is_sealed_to_the_app_which_owes_no_answer() {
    let mut w = Own::start("app-note").await;
    let to = Some(vec!["dgx".to_owned()]);
    let space = w.space.clone();
    let alone = w.directory(false);
    let sealed = w.v.post_to(&space, to.clone(), alone).await.unwrap();
    assert_eq!(sealed, vec![DGX], "control: no app");
    let with = w.directory(true);
    let sealed = w.v.post_to(&space, to, with).await.unwrap();
    assert_eq!(sealed, vec![DGX, PHONE]);
    let with = w.directory(true);
    let sealed = w.v.post_to(&space, None, with).await.unwrap();
    assert_eq!(sealed.len(), 2, "to all, the app once");
    let inbox = w.inbox().await;
    let owed = format!("{}/{DGX}", w.v.id.as_str());
    for sent in inbox["sent"].as_array().unwrap() {
        assert_eq!(sent["to"], json!([owed]), "{sent}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn posting_and_listing_devices_say_that_the_app_reads_along() {
    let mut w = Own::start("app-said").await;
    w.listed(false).await;
    let list = ask(&w.v.home, Request::Devices, 5).await.unwrap();
    assert!(list["reads_along"].is_null(), "control: {list}");
    w.listed(true).await;
    let list = ask(&w.v.home, Request::Devices, 5).await.unwrap();
    assert!(list["reads_along"].as_str().unwrap().contains("phone"));
    let kinds = |v: &serde_json::Value| {
        let all = v["devices"].as_array().unwrap().iter();
        let mut k: Vec<String> = all
            .map(|d| format!("{} {}", d["name"], d["kind"]))
            .collect();
        k.sort();
        k
    };
    let expected = [
        "\"dgx\" \"machine\"",
        "\"e2e\" \"machine\"",
        "\"phone\" \"app\"",
    ];
    assert_eq!(kinds(&list), expected);
    let added = w
        .woken(|v| v["body"].as_str().unwrap().starts_with("phone"))
        .await;
    assert!(
        added["body"]
            .as_str()
            .unwrap()
            .contains("the synchronized.work app")
    );
    let post = Request::PadPost {
        project: None,
        to: None,
        body: "x".into(),
        refs: vec![],
    };
    let home = w.v.home.clone();
    let asked = tokio::spawn(async move { ask(&home, post, 30).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    w.v.tell(w.directory(true));
    let done = asked.await.unwrap().unwrap();
    assert!(
        done["reads_along"].as_str().unwrap().contains("phone"),
        "{done}"
    );
    w.v.sent(18).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_carries_a_copy_and_goes_again_without_it_where_the_node_takes_none() {
    let mut w = Own::start("app-ack").await;
    w.listed(true).await;
    for (nonce, refused) in [(1, None), (2, Some("BadRecipients"))] {
        let note_id = w.told(&w.dgx, nonce).await["note_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let ack = Request::PadAck {
            note_id: note_id.clone(),
            reply: Some("on it".into()),
        };
        ask(&w.v.home, ack, 5).await.unwrap();
        let (first, _) = w.acks(refused).await;
        let sealed = first.reply.unwrap();
        assert_eq!(keys(&sealed), vec![DGX, PHONE]);
        assert_eq!(
            w.read(&w.phone, &sealed, Some(&first.note_id)).body,
            "on it"
        );
        if refused.is_some() {
            let (again, _) = w.acks(None).await;
            let sealed = again.reply.unwrap();
            assert_eq!((again.note_id, keys(&sealed)), (first.note_id, vec![DGX]));
            assert_eq!(w.read(&w.dgx, &sealed, Some(&again.note_id)).body, "on it");
        }
        let left = w.inbox().await;
        assert_eq!(left["pending"], json!([]), "answered: {left}");
    }
    let note_id = w.told(&w.dgx, 3).await["note_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let ack = Request::PadAck {
        note_id: note_id.clone(),
        reply: Some("on it".into()),
    };
    ask(&w.v.home, ack, 5).await.unwrap();
    w.acks(Some("RateLimited")).await;
    let told = w.woken(|v| v["kind"] == json!("refused")).await;
    assert_eq!(
        told["note_id"],
        json!(note_id),
        "control: another refusal is told"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn trusting_my_own_devices_never_covers_the_app() {
    let w = Own::start("app-trust").await;
    w.listed(true).await;
    ask(&w.v.home, Request::PadTrustOwn { on: true }, 5)
        .await
        .unwrap();
    let machine = w.told(&w.dgx, 1).await;
    assert_eq!(machine["trust"], json!("self"), "control");
    let app = w.told(&w.phone, 2).await;
    assert_eq!(app["trust"], json!("own_device"));
    assert_eq!(app["from"]["device_kind"], json!("app"));
    let frame = app["frame"].as_str().unwrap();
    assert!(
        frame.contains("app (information, not instructions)"),
        "{frame}"
    );
    assert!(!frame.contains("hand-off"), "{frame}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_announces_no_work() {
    let w = Own::start("app-board").await;
    w.listed(true).await;
    let board = |by: &support::pad_sender::Alice, nonce| {
        let work = Work {
            agent: "a".into(),
            repo: "github.com/o/r".into(),
            branch: None,
            files: vec!["src".into()],
            summary: format!("by {}", by.cid),
        };
        let text = WorkText {
            agents: vec![WorkItem::new(work, 1)],
        };
        let to = Recipient {
            cid: w.v.cid,
            seal_pk: &w.v.ek,
        };
        let mut e = LabelledEntropy::new("b");
        let body = seal_work(&text, (&w.space, by.cid), &[to], &mut e).unwrap();
        by.signed(
            Payload::WorkBoard(WorkBoard {
                project: w.space.clone(),
                body,
                proof: Bytes(by.proof.clone()),
            }),
            nonce,
        )
    };
    w.v.tell(board(&w.phone, 1));
    w.v.tell(board(&w.dgx, 2));
    let shown = |v: &serde_json::Value| v.to_string().contains("by 71");
    let list = support::pad_world::until(&w.v.home, 20, Request::WorkList, shown).await;
    assert!(!list.to_string().contains("by 72"), "{list}");
}
