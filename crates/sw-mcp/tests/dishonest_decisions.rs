#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What an owner's machine decides about a project's members when the node or another machine of
//! the owner's is dishonest. The daemon is the production one.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::dishonest::{Victim, bob, join_pending, list, owner, pending};
use support::pad_sender::device;
use support::pad_world::{ask, home_for, issuer, person};
use sw_mcp::ipc::Request;
use sw_model::IdFp;
use sw_model::membership::Statement;
use sw_model::space::own_space;
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;

fn members(confirm: &[&IdFp], remove: &[&IdFp]) -> Request {
    let ids = |all: &[&IdFp]| all.iter().map(|id| id.as_str().to_owned()).collect();
    Request::ProjectMembers {
        project: "p".into(),
        confirm: ids(confirm),
        remove: ids(remove),
    }
}

async fn next_list(v: &mut Victim) -> Members {
    let Payload::Members(m) = v.sent(27).await else {
        unreachable!()
    };
    m
}

/// The first list leaves out whoever it does not name, so it waits until the node has said
/// whom it lists, and then says who is missing. So it does where another machine of the owner's
/// made the project, and this one knows nothing of it.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_list_names_everybody_the_node_lists() {
    names_them_all(owner("dec-first").await).await;
    let (identity, id) = person(0xA1);
    let home = home_for("dec-unknown", &identity).await;
    names_them_all(Victim::start(home, id).await).await;
}

async fn names_them_all(mut v: Victim) {
    let (eve, carol) = (device(&issuer(), 0xEE, 0x71, 71), person(0xC3).1);
    let (home, partly) = (v.home.clone(), members(&[&carol], &[]));
    let asked = tokio::spawn(async move { ask(&home, partly, 30).await });
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!asked.is_finished(), "it waits");
    v.tell(v.directory("p", &[&eve]));
    let partly = asked.await.unwrap().unwrap_err();
    assert!(partly.contains(eve.id.as_str()), "{partly}");
    let done = v.stored(members(&[&carol], &[&eve.id])).await.unwrap();
    assert_eq!(done["members"], json!([carol.as_str()]));
}

/// Her laptop took Carol out. Retiring it, this machine says so itself from then on.
#[tokio::test(flavor = "multi_thread")]
async fn this_machine_takes_over_the_removals_of_one_it_signs_out() {
    let said = retires_the_laptop("dec-over", None).await;
    let carol = person(0xC3).1;
    assert!(said.people[&carol].read.is_none() && said.people[&carol].out_at > 0);
}

/// It signed about somebody else in between, and no longer says itself that Carol is in. The
/// user hears of her all the same.
#[tokio::test(flavor = "multi_thread")]
async fn whom_a_signed_out_machine_took_out_is_named_also_later() {
    retires_the_laptop("dec-later", Some(&person(0xF6).1)).await;
}

/// The laptop let Dave in and took Carol out; what this machine signs when it retires it.
async fn retires_the_laptop(tag: &str, between: Option<&IdFp>) -> Statement<[u8; 32], IdFp> {
    let mut v = owner(tag).await;
    let laptop = device(&issuer(), 0xA1, 0x63, 63);
    let (carol, dave) = (person(0xC3).1, person(0xD4).1);
    v.tell(v.directory(&own_space(&v.id), &[&laptop]));
    v.devices(2).await;
    v.tell(v.directory("p", &[]));
    v.stored(members(&[&carol], &[])).await.unwrap();
    v.tell(list(&laptop, &[], 1, &[&dave], &[&carol]));
    let keep = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: true,
    };
    // The list has arrived once this machine answers from it.
    let known = |l: &Value| l.to_string().contains(dave.as_str());
    support::pad_world::until(&v.home, 20, Request::ProjectList, known).await;
    if let Some(other) = between {
        v.stored(members(&[other], &[])).await.unwrap();
    }
    let done = ask(&v.home, keep, 10).await.unwrap();
    assert_eq!(done["only_it_had_let_in"], json!({}));
    assert_eq!(done["it_had_taken_out"]["p"], json!([carol.as_str()]));
    let said = next_list(&mut v).await.statement();
    assert!(said.people[&dave].read.is_some());
    said
}

/// A thief says to have read removals not made yet. Nothing this machine signs takes Eve out,
/// so it names the machine that has to be signed out.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_a_thief_undoes_in_advance_names_the_thiefs_machine() {
    let mut v = owner("dec-ahead").await;
    let laptop = device(&issuer(), 0xA1, 0x63, 63);
    let eve = device(&issuer(), 0xEE, 0x71, 71);
    v.tell(v.directory(&own_space(&v.id), &[&laptop]));
    v.devices(2).await;
    let kid = sw_mcp::store::load_keys(&v.home).unwrap();
    let kid = sw_crypto::kid_of(kid.sign.public_key());
    v.tell(list(&laptop, &[(kid, u64::MAX)], 1, &[&eve.id], &[]));
    let all = v.directory("p", &[&eve]);
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![71]);
    let done = v.stored(members(&[], &[&eve.id])).await.unwrap();
    let by = &done["taken_out_here_but_let_in_by"][eve.id.as_str()];
    assert_eq!(*by, json!(["laptop"]));
    let out = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: false,
    };
    ask(&v.home, out, 10).await.unwrap();
    assert!(v.post("p", all).await.is_err(), "she is out");
}

#[tokio::test(flavor = "multi_thread")]
async fn accepting_a_request_lets_in_the_person_who_was_shown() {
    let mut v = owner("mem-swap").await;
    let (eve, carol) = (person(0xEE).1, person(0xC3).1);
    let list_them = || Request::JoinRequests { project: None };
    let accept = || Request::JoinAnswer {
        request_id: "09".repeat(32),
        accept: true,
        reason: None,
    };
    v.tell(v.directory("p", &[]));
    // Nobody asked, so nothing is taken from it.
    v.tell(join_pending(vec![pending(&eve)]));
    tokio::time::sleep(Duration::from_secs(1)).await;
    let unseen = ask(&v.home, accept(), 10).await.unwrap_err();
    assert!(unseen.contains("list the requests first"), "{unseen}");
    let shown = v
        .asks_and_is_shown(list_them(), vec![pending(&carol)])
        .await;
    assert_eq!(shown["requests"][0]["person"], json!(carol.as_str()));
    let done = v.stored(accept()).await.unwrap();
    assert_eq!(done["who"]["person"], json!(carol.as_str()));
    let known = ask(&v.home, Request::ProjectList, 5).await.unwrap();
    let known = known["projects"]["p"]["decisions"].to_string();
    assert!(known.contains(carol.as_str()) && !known.contains(eve.as_str()));
    // The same request as two people's, in one answer or in two, is nobody's.
    let both = vec![pending(&carol), pending(&eve)];
    v.asks_and_is_shown(list_them(), both).await;
    let disputed = ask(&v.home, accept(), 10).await.unwrap_err();
    assert!(disputed.contains("two people"), "{disputed}");
}

/// The node reports each member under the other's id.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_goes_to_the_id_it_names_whatever_the_node_calls_people() {
    let mut v = bob("mem-names").await;
    let (alice, eve) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xEE, 0x71, 71),
    );
    let me = v.id.clone();
    v.tell(list(&alice, &[], 1, &[&me, &eve.id], &[]));
    let all = v.directory("p", &[&alice, &eve]);
    let Ok(SwMessage::Unsigned(Payload::PadDirectory(mut d))) = SwMessage::from_bytes(&all) else {
        unreachable!()
    };
    for m in d.members.iter_mut().flatten() {
        let other = if m.id_fp == eve.id { &alice } else { &eve };
        m.display = other.id.as_str().to_owned();
    }
    let all = SwMessage::Unsigned(Payload::PadDirectory(d))
        .to_bytes()
        .unwrap();
    for meant in [&alice, &eve] {
        let to = Some(vec![meant.id.as_str().to_owned()]);
        assert_eq!(
            v.post_to("p", to, all.clone()).await.unwrap(),
            vec![meant.cid]
        );
    }
}
