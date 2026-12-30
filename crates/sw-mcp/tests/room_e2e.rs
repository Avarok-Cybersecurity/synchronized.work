#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! An owner's two machines and a node with little room, both production code over the real
//! Citadel SDK: what the node refuses for want of room never keeps anybody in.
//!
//! Stand-ins as in `pad_e2e`: the project is loaded from the node's store, and the sign-in
//! issuer is the identity crate's `ServerKey` from the C0 KAT seed.

mod support;

use serde_json::{Value, json};
use support::pad_world::*;
use sw_mcp::ipc::Request;
use sw_model::IdFp;

/// Two lists and two people, 24 KiB each, but not three.
const ROOM: &str = "92000";

fn members(confirm: &[&IdFp], remove: &[&IdFp]) -> Request {
    let ids = |all: &[&IdFp]| all.iter().map(|id| id.as_str().to_owned()).collect();
    Request::ProjectMembers {
        project: "p".into(),
        confirm: ids(confirm),
        remove: ids(remove),
    }
}

fn shown() -> Request {
    Request::PadMembers {
        project: Some("p".into()),
    }
}

fn is_in(v: &Value, who: &IdFp) -> bool {
    let all = v["members"].as_array().into_iter().flatten();
    let mut theirs = all.filter(|m| m["id_fp"] == json!(who.as_str()));
    theirs.any(|m| m["confirmed_by_the_owner"] == json!(true))
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_room_for_another_member_a_removal_still_reaches_everybody() {
    let (alice, bob, eve) = (person(0xA1), person(0xB2), person(0xEE));
    let dave = person(0xD4).1;
    let store = MemStore::default();
    project(&store, &alice.1, &[&bob.1, &eve.1]);
    let mut v = vars::complete();
    let room = sw_node::limits::VAR_PAD_BYTES_PER_PERSON;
    v.0.insert(room, ROOM.into());
    let (port, _core) = start_node_with(store, v);
    let mut homes = Vec::new();
    for (name, who) in [
        ("desk", &alice),
        ("phone", &alice),
        ("bob", &bob),
        ("eve", &eve),
    ] {
        let home = home_for(&format!("room-{name}"), &who.0).await;
        let known = json!({ "projects": { "p": { "name": "Acme", "role": "member",
            "owner": alice.1.as_str(), "at": 1 } } });
        sw_mcp::home::write_private(&home.projects(), known.to_string().as_bytes()).unwrap();
        homes.push((Running::start(&home, port), home));
    }
    let [(_, desk), (_, phone), (_, bobs), _] = &homes[..] else {
        unreachable!()
    };
    let both = |v: &Value| [&bob.1, &eve.1].iter().all(|p| is_in(v, p));
    let policy = Request::PadPolicy {
        project: "p".into(),
        retention_hours: 24,
    };
    until(desk, 180, policy, |_| true).await;
    for home in [desk, phone] {
        until(home, 180, shown(), |v| {
            v.to_string().contains(eve.1.as_str())
        })
        .await;
    }
    ask(desk, members(&[&bob.1, &eve.1], &[]), 30)
        .await
        .unwrap();
    until(bobs, 60, shown(), both).await;
    until(phone, 60, shown(), both).await;
    // The phone fills the room. What the node has of the desk still says that Eve is in.
    ask(phone, members(&[&dave], &[&eve.1]), 30).await.unwrap();
    let out = |who: &IdFp| {
        let who = who.clone();
        move |v: &Value| !is_in(v, &who)
    };
    until(desk, 60, shown(), out(&eve.1)).await;

    let refused = ask(desk, members(&[&eve.1], &[]), 30).await;
    assert!(refused.unwrap_err().contains("StorageFull"));
    ask(desk, members(&[], &[&bob.1]), 30).await.unwrap();
    until(phone, 60, shown(), out(&bob.1)).await;
    for home in [desk, phone] {
        let list = ask(home, Request::ProjectList, 30).await.unwrap();
        let lets_in = |who: &IdFp| {
            let lists = list["projects"]["p"]["decisions"].as_object().unwrap();
            let read = |l: &Value| l["people"][who.as_str()]["read"].clone();
            lists.values().filter(|l| read(l).is_object()).count()
        };
        assert_eq!((lets_in(&eve.1), lets_in(&dave)), (0, 1), "{list}");
    }
    // He is told too; the node answers his questions about the project no more.
    let told = |v: &Value| {
        let lists = v["projects"]["p"]["decisions"].as_object().unwrap();
        let out = |l: &Value| l["people"][bob.1.as_str()]["out_at"].as_u64() > Some(0);
        lists.values().any(out)
    };
    until(bobs, 60, Request::ProjectList, told).await;
}
