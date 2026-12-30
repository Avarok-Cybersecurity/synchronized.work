#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! A hand-off with a machine that runs an `sw-mcp` from before them, played by hand: it shows
//! an offer as a note, and its agent's answer comes back as an answer to a note.

mod support;

use serde_json::json;
use support::dishonest::receipt_saying;
use support::own_world::*;
use sw_mcp::ipc::{HandRequest, OfferIn, Request};
use sw_protocol::agent::{AgentAt, Named};
use sw_protocol::pad::{Place, Recipient, seal_text};
use sw_protocol::payload::{PadAck, PadText, Payload};
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;

#[tokio::test(flavor = "multi_thread")]
async fn an_older_machine_sees_a_note_and_its_answer_is_shown() {
    let mut w = Own::start("hand-older").await;
    w.listed(true).await;
    let offer = OfferIn {
        to: "dgx/claude".into(),
        goal: "count the tests".into(),
        known: None,
        repo: None,
        files: vec![],
        limits: None,
        not_to_touch: None,
        done_means: "the number".into(),
        answer_by_minutes: 30,
        quiet_minutes: None,
    };
    let offer = Request::Hand(HandRequest::Offer(offer));
    w.as_agent("grok", offer).await.unwrap();
    let bytes = w.v.sent_bytes(18).await;
    w.v.tell(receipt_saying(&bytes, None));
    let Payload::PadNote(n) = support::device::signed(&bytes).1.payload else {
        unreachable!()
    };
    assert_eq!(keys(&n.body), vec![DGX, PHONE], "the app reads along");
    let own = sw_mcp::store::load_keys(&w.v.home).unwrap();
    let kid = sw_crypto::kid_of(own.sign.public_key());
    let (text, named) = w.read(&w.dgx, &n.body, None).named(&kid);
    let first = text.body.lines().next().unwrap();
    assert!(
        first.starts_with("Hand-off ") && first.ends_with("e2e/grok offers a job"),
        "{first}"
    );
    assert!(text.body.contains("\ngoal: \"count the tests\""));
    assert_eq!(named.to[0].agent.as_str(), "claude");

    let id = support::dishonest::id_of(&bytes);
    let reply = PadText {
        body: "I will".into(),
        refs: vec![],
    };
    let named = Named {
        from: Some(AgentAt::new("dgx", &w.dgx.kid(), "claude".parse().unwrap())),
        to: vec![],
    };
    let place = Place {
        project: &w.space,
        writer: &w.dgx.kid(),
        about: Some(&id),
    };
    let reply = reply.naming(&named).bound(place).unwrap();
    let to = Recipient {
        cid: w.v.cid,
        seal_pk: &w.v.ek,
    };
    let reply = seal_text(&reply, &[to], &mut LabelledEntropy::new("reply")).unwrap();
    let ack = PadAck {
        project: w.space.clone(),
        note_id: id,
        reply: Some(reply),
        proof: Bytes(w.dgx.proof.clone()),
    };
    w.v.tell(w.dgx.signed(Payload::PadAck(ack), 7));
    // It met the other machine and the app before.
    let mut got = w.next(Some("grok"), 0, 10).await;
    while got["kind"] == json!("device_added") {
        let after = got["cursor"].as_u64().unwrap();
        got = w.next(Some("grok"), after, 10).await;
    }
    assert_eq!(
        (&got["kind"], &got["reply"]),
        (&json!("ack"), &json!("I will")),
        "{got}"
    );
}
