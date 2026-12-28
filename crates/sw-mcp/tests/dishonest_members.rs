#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Who is in a project when the node swaps, hides or replays, or one of the owner's machines is
//! stolen. The daemon is the production one.

mod support;

use serde_json::{Value, json};
use support::dishonest::{bob, list, owner, sign_out};
use support::pad_sender::{Alice, device, note_in};
use support::pad_world::{ask, issuer, person, until};
use sw_mcp::ipc::Request;
use sw_protocol::payload::*;

fn members(confirm: &[&Alice], remove: &[&Alice]) -> Request {
    let ids = |all: &[&Alice]| all.iter().map(|d| d.id.as_str().to_owned()).collect();
    Request::ProjectMembers {
        project: "p".into(),
        confirm: ids(confirm),
        remove: ids(remove),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_whom_the_owner_signed_for_is_sealed_to_and_a_removal_stands() {
    let mut v = bob("mem-lists").await;
    let (desk, phone) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x63, 63),
    );
    let (eve, me) = (device(&issuer(), 0xEE, 0x71, 71), v.id.clone());
    let carol = person(0xC3).1;
    let all = v.directory("p", &[&desk, &eve]);
    let alone = v.post("p", all.clone()).await.unwrap();
    assert_eq!(alone, vec![61], "the node's word adds nobody");
    v.tell(list(&eve, &[], 1, &[&me, &eve.id], &[]));
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![61], "nor Eve");

    let with = list(&desk, &[], 1, &[&me, &eve.id], &[]);
    v.tell(with.clone());
    let mut to = v.post("p", all.clone()).await.unwrap();
    to.sort();
    assert_eq!(to, vec![61, 71], "control: the owner's word does");

    v.tell(list(&desk, &[], 2, &[&me], &[&eve.id]));
    v.tell(with);
    // Her phone, from which the node hid the removal, admits somebody and still lists Eve.
    v.tell(list(
        &phone,
        &[(desk.kid(), 1)],
        9,
        &[&me, &eve.id, &carol],
        &[],
    ));
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![61], "removed");
    v.tell(note_in("p", &eve, None, v.cid, &v.ek, 7));
    v.tell(note_in("p", &desk, None, v.cid, &v.ek, 8));
    let some = |i: &Value| !i["pending"].as_array().unwrap().is_empty();
    let inbox = until(&v.home, 20, Request::PadInbox { project: None }, some).await;
    let inbox = inbox["pending"].as_array().unwrap();
    assert_eq!(inbox.len(), 1, "nor is she read: {inbox:?}");
    assert_eq!(inbox[0]["confirmed_member"], json!(true));
}

/// The thief signs the last word there is, then is signed out.
#[tokio::test(flavor = "multi_thread")]
async fn a_thief_of_the_owners_phone_leaves_nobody_in() {
    let mut v = bob("mem-thief").await;
    let (desk, phone) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x63, 63),
    );
    let (eve, me) = (device(&issuer(), 0xEE, 0x71, 71), v.id.clone());
    let all = v.directory("p", &[&desk, &phone, &eve]);
    v.tell(list(&desk, &[], 1, &[&me], &[]));
    let read = [(desk.kid(), u64::MAX)];
    v.tell(list(&phone, &read, u64::MAX, &[&eve.id], &[&me]));
    v.tell(sign_out(&desk, &phone));
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![61]);
    let carol = device(&issuer(), 0xC3, 0x73, 73);
    let read = [(phone.kid(), u64::MAX)];
    v.tell(list(&desk, &read, 2, &[&me, &carol.id], &[]));
    let all = v.directory("p", &[&desk, &eve, &carol]);
    let mut to = v.post("p", all).await.unwrap();
    to.sort();
    assert_eq!(to, vec![61, 73], "control: the owner goes on");
}

/// Her desk let Eve in, her phone took her out, and the phone is retired: for good, or after
/// somebody made it let Eve in again.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_outlives_the_machine_that_made_it() {
    let mut v = bob("mem-retired").await;
    let (desk, phone) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x63, 63),
    );
    let (eve, me) = (device(&issuer(), 0xEE, 0x71, 71), v.id.clone());
    let all = v.directory("p", &[&desk, &eve]);
    let first = list(&desk, &[], 1, &[&me, &eve.id], &[]);
    v.tell(first.clone());
    v.tell(list(&phone, &[(desk.kid(), 1)], 1, &[], &[&eve.id]));
    v.tell(list(&phone, &[(desk.kid(), 1)], 2, &[&eve.id], &[]));
    v.tell(sign_out(&desk, &phone));
    v.tell(first);
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![61]);
    v.tell(list(&desk, &[(phone.kid(), 2)], 2, &[&me, &eve.id], &[]));
    let mut to = v.post("p", all).await.unwrap();
    to.sort();
    assert_eq!(to, vec![61, 71], "control: let in again");
}

/// The same from the owner's side: she hears of it, and signing the phone out undoes it.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_hears_what_her_other_devices_decide_and_can_undo_it() {
    let mut v = owner("mem-owner").await;
    let phone = device(&issuer(), 0xA1, 0x63, 63);
    let (eve, carol) = (
        device(&issuer(), 0xEE, 0x71, 71),
        device(&issuer(), 0xC3, 0x73, 73),
    );
    let own = sw_model::space::own_space(&v.id);
    v.tell(v.directory("p", &[]));
    v.tell(v.directory(&own, &[&phone]));
    v.devices(2).await;
    let all = v.directory("p", &[&eve, &carol]);
    v.stored(members(&[&carol], &[])).await.unwrap();
    v.tell(list(&phone, &[], u64::MAX, &[&eve.id], &[]));
    let changed = |i: &Value| i.to_string().contains(eve.id.as_str());
    let wait = |after| Request::PadWait {
        after,
        max_wait_s: 10,
        agent: None,
    };
    let mut told = ask(&v.home, wait(0), 15).await.unwrap();
    while !changed(&told) {
        let after = told["cursor"].as_u64().unwrap();
        told = ask(&v.home, wait(after), 15).await.unwrap();
        assert_ne!(told["timeout"], json!(true), "she is told");
    }
    assert_eq!(told["kind"], json!("members_changed"));
    let mut to = v.post("p", all.clone()).await.unwrap();
    to.sort();
    assert_eq!(to, vec![71, 73], "control: the phone was hers");
    let out = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: false,
    };
    let done = v.stored(out).await.unwrap();
    assert_eq!(done["only_it_had_let_in"]["p"], json!([eve.id.as_str()]));
    assert_eq!(v.post("p", all).await.unwrap(), vec![73]);
}

#[tokio::test(flavor = "multi_thread")]
async fn retiring_the_machine_that_let_people_in_can_keep_them() {
    let mut v = owner("mem-retire").await;
    let laptop = device(&issuer(), 0xA1, 0x63, 63);
    let carol = device(&issuer(), 0xC3, 0x73, 73);
    let own = sw_model::space::own_space(&v.id);
    v.tell(v.directory(&own, &[&laptop]));
    v.devices(2).await;
    v.tell(list(&laptop, &[], 1, &[&carol.id], &[]));
    let all = v.directory("p", &[&carol]);
    assert_eq!(v.post("p", all.clone()).await.unwrap(), vec![73], "control");
    let out = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: true,
    };
    ask(&v.home, out, 10).await.unwrap();
    let Payload::Members(m) = v.sent(27).await else {
        unreachable!()
    };
    assert!(
        m.statement().people[&carol.id].read.is_some(),
        "signed again here"
    );
    assert_eq!(v.post("p", all).await.unwrap(), vec![73]);
}
