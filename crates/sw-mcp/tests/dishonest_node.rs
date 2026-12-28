#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a machine does with a node that lists the wrong readers, hides or repeats machines, or
//! passes on notes and boards that are not its writer's. The daemon is the production one.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::dishonest::{Victim, bob, copied, list, sign_out, sign_out_of};
use support::pad_sender::{bound_note, device, note_in};
use support::pad_world::{ask, home_for, issuer, person, signed_in_for, until};
use sw_crypto::kid_of;
use sw_mcp::ipc::Request;
use sw_model::space::own_space;
use sw_protocol::body::Body;
use sw_protocol::payload::Payload;
use sw_protocol::signed::SwMessage;

#[tokio::test(flavor = "multi_thread")]
async fn nobody_else_gets_into_a_private_space() {
    let mut v = bob("dis-own").await;
    let own = own_space(&v.id);
    let (stranger, laptop) = (
        device(&issuer(), 0xEE, 0x71, 71),
        device(&issuer(), 0xB2, 0x72, 72),
    );
    let alone = v.directory(&own, &[&stranger]);
    let refused = v.post(&own, alone).await.unwrap_err();
    assert!(refused.contains("no other device"), "{refused}");
    v.devices(1).await;
    let both = v.directory(&own, &[&stranger, &laptop]);
    assert_eq!(v.post(&own, both).await.unwrap(), vec![72], "control: mine");
    // It was in the first directory that listed it, and still is said to be new.
    let wait = Request::PadWait {
        after: 0,
        max_wait_s: 5,
        agent: None,
    };
    let told = ask(&v.home, wait, 5).await.unwrap();
    assert_eq!(told["kind"], json!("device_added"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_out_holds_here_without_the_node() {
    let mut v = bob("dis-signout").await;
    let own = own_space(&v.id);
    let thief = device(&issuer(), 0xB2, 0x72, 72);
    let both = v.directory(&own, &[&thief]);
    v.tell(both.clone());
    v.devices(2).await;
    let question = note_in(&own, &thief, None, v.cid, &v.ek, 7);
    v.tell(question);
    let has_note = |i: &Value| i["pending"].as_array().is_some_and(|p| !p.is_empty());
    let inbox = Request::PadInbox { project: None };
    until(&v.home, 20, inbox.clone(), has_note).await;

    // Ordered here; the node takes it and says nothing.
    let order = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: false,
    };
    let home = v.home.clone();
    tokio::spawn(async move { ask(&home, order, 60).await });
    v.sent(26).await;
    v.tell(both.clone());
    v.devices(1).await;
    assert!(v.post(&own, both).await.is_err(), "nothing is sealed to it");
    let left = ask(&v.home, inbox, 5).await.unwrap();
    assert_eq!(left["pending"], json!([]), "nor is it answered");

    // The thief's own order against this machine counts for nothing.
    let mine = sw_mcp::store::load_keys(&v.home).unwrap();
    v.tell(sign_out_of(
        &thief,
        kid_of(mine.sign.public_key()),
        &v.proof,
    ));
    tokio::time::sleep(Duration::from_secs(2)).await;
    v.devices(1).await;
    assert!(v.home.assertion().exists(), "not erased");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_colleagues_sign_out_is_taken_from_them_alone() {
    let mut v = bob("dis-colleague").await;
    let phone = device(&issuer(), 0xA1, 0x61, 61);
    let desk = device(&issuer(), 0xA1, 0x63, 63);
    let eve = device(&issuer(), 0xEE, 0x71, 71);
    let all = v.directory("p", &[&phone, &desk]);
    v.tell(sign_out(&eve, &phone));
    let mut to = v.post("p", all.clone()).await.unwrap();
    to.sort();
    assert_eq!(to, vec![61, 63], "control: nobody else signs Alice out");
    v.tell(sign_out(&desk, &phone));
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![63]);
    v.tell(sign_out(&phone, &desk));
    assert_eq!(v.post("p", all).await.unwrap(), vec![63], "too late");
}

/// The notes of a Device signed out since are done with; those of a person taken out since are
/// still shown, as no member's, and are not replied to.
#[tokio::test(flavor = "multi_thread")]
async fn no_reply_is_sealed_to_a_writer_who_is_gone_since() {
    let mut v = bob("dis-reply").await;
    let (phone, desk) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x63, 63),
    );
    let (eve, me) = (device(&issuer(), 0xEE, 0x71, 71), v.id.clone());
    v.tell(list(&desk, &[], 1, &[&me, &eve.id], &[]));
    let all = v.directory("p", &[&phone, &desk, &eve]);
    v.post("p", all.clone()).await.unwrap();
    for (from, nonce) in [(&eve, 7), (&desk, 8), (&phone, 9)] {
        v.tell(note_in("p", from, None, v.cid, &v.ek, nonce));
    }
    let holds = |n: usize| move |i: &Value| i["pending"].as_array().is_some_and(|p| p.len() == n);
    let inbox = Request::PadInbox { project: None };
    until(&v.home, 20, inbox.clone(), holds(3)).await;
    v.tell(sign_out(&desk, &phone));
    v.tell(list(&desk, &[], 2, &[&me], &[&eve.id]));
    // The node goes on listing them.
    assert_eq!(v.post("p", all).await.unwrap(), vec![63]);
    let left = until(&v.home, 20, inbox, holds(2)).await;
    let (hers, control) = (&left["pending"][0], &left["pending"][1]);
    assert_eq!(hers["confirmed_member"], json!(false));
    assert_eq!(control["confirmed_member"], json!(true));
    let ack = |note: &Value, reply: Option<&str>| Request::PadAck {
        note_id: note["note_id"].as_str().unwrap().to_owned(),
        reply: reply.map(str::to_owned),
    };
    let refused = ask(&v.home, ack(hers, Some("secret")), 10).await;
    assert!(refused.unwrap_err().contains("without a reply"));
    let answered = ask(&v.home, ack(control, Some("hi")), 10).await;
    assert!(answered.is_ok(), "control: {answered:?}");
}

/// Eve may read Alice's note. She signs its ciphertext as her own, and Alice's own phone is
/// made to say it in another project.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_is_read_as_its_writers_and_in_its_own_project_only() {
    let v = bob("dis-copy").await;
    let (alice, eve) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xEE, 0x71, 71),
    );
    let me = v.id.clone();
    v.tell(list(&alice, &[], 1, &[&me, &eve.id], &[]));
    let note = bound_note("p", &alice, v.cid, &v.ek, 7);
    let old = note_in("p", &alice, None, v.cid, &v.ek, 8);
    v.tell(copied(&note, &eve, "p"));
    v.tell(copied(&note, &alice, "q"));
    v.tell(copied(&old, &eve, "p"));
    v.tell(note);
    let two = |i: &Value| i["pending"].as_array().is_some_and(|p| p.len() == 2);
    let got = until(&v.home, 20, Request::PadInbox { project: None }, two).await;
    let from = |n: usize| got["pending"][n]["from"].to_string();
    assert!(
        from(0).contains(eve.id.as_str()),
        "it names no writer: {got}"
    );
    assert!(from(1).contains(alice.id.as_str()), "{got}");
    assert_eq!(got["pending"][1]["refs"], json!(["PR 1"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_colleagues_board_counts_for_shared_repositories_and_as_its_own_sender_only() {
    let mut v = bob("dis-board").await;
    let (phone, desk) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x63, 63),
    );
    let all = v.directory("p", &[&phone, &desk]);
    v.post("p", all).await.unwrap();
    let repos = ["github.com/o/shared", "github.com/o/other"];
    let body = v.board_from(phone.cid, &repos);
    v.tell(v.board(&desk, body.clone()));
    v.tell(v.board(&phone, body));
    let some = |w: &Value| w["others"].as_array().is_some_and(|o| !o.is_empty());
    let seen = until(&v.home, 20, Request::WorkList, some).await;
    let seen = seen["others"].as_array().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0]["repo"], json!(repos[0]));
}

/// The node goes silent about a Device whose sign-in ran out since: an ENROL made now would be
/// refused everywhere, so none is made, and the good one is kept.
#[tokio::test(flavor = "multi_thread")]
async fn an_enrolment_is_not_spoilt_once_its_sign_in_ran_out() {
    const VALID_S: u64 = 60;
    let (identity, id) = person(0xB3);
    let home = home_for("dis-expired", &identity).await;
    signed_in_for(&home, "e2e", &identity, VALID_S);
    let mut v = Victim::start(home, id).await;
    assert!(!v.home.enrol_proof().exists(), "the node has not listed it");
    v.tell(v.directory(&own_space(&v.id), &[]));
    v.devices(1).await;
    assert_eq!(std::fs::read(v.home.enrol_proof()).unwrap(), v.proof);
    v.stop();
    tokio::time::sleep(Duration::from_secs(VALID_S)).await;
    v.start_again();
    v.node.next(60).await;
    // Longer than a Device waits for the node to list it.
    let end = tokio::time::Instant::now() + Duration::from_secs(36);
    while let Ok(Some(sent)) = tokio::time::timeout_at(end, v.node.from_device.recv()).await {
        if let Ok(SwMessage::Signed { signed, .. }) = SwMessage::from_bytes(&sent) {
            let payload = Body::from_bytes(&signed.body.0).unwrap().payload;
            assert!(!matches!(payload, Payload::Enrol(_)), "enrolled again");
        }
    }
    assert_eq!(std::fs::read(v.home.enrol_proof()).unwrap(), v.proof);
}

#[tokio::test(flavor = "multi_thread")]
async fn hiding_or_repeating_a_device_does_not_keep_it_signed_in() {
    let mut v = bob("dis-hide").await;
    let own = own_space(&v.id);
    let (stolen, other) = (
        device(&issuer(), 0xB2, 0x72, 72),
        device(&issuer(), 0xB2, 0x73, 73),
    );
    let out = |device: String| Request::DeviceSignOut {
        device,
        keep: false,
    };
    let twice = v.directory(&own, &[&stolen, &stolen]);
    assert_eq!(v.post(&own, twice).await.unwrap(), vec![72]);
    v.devices(2).await;
    ask(&v.home, out("laptop".into()), 10).await.unwrap();
    v.devices(1).await;

    v.tell(v.directory(&own, &[&other]));
    v.devices(2).await;
    v.tell(v.directory(&own, &[]));
    let hidden = |l: &Value| {
        let mut all = l["devices"].as_array().unwrap().iter();
        all.any(|d| d["listed_by_the_node"] == json!(false))
    };
    until(&v.home, 20, Request::Devices, hidden).await;
    let key = data_encoding::HEXLOWER.encode(&other.kid());
    ask(&v.home, out(key), 10).await.unwrap();
    let both = v.directory(&own, &[&stolen, &other]);
    assert!(v.post(&own, both).await.is_err(), "neither is written to");
}
