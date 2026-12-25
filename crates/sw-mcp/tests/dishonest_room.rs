#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Lists of members there is no room for, at the node or here. The daemon is the production one.

mod support;

use serde_json::{Value, json};
use support::dishonest::{list, no_room_for, owner, owner_untold, receipt};
use support::pad_sender::device;
use support::pad_world::{ask, issuer, person, until};
use sw_mcp::ipc::Request;
use sw_model::IdFp;
use sw_model::membership::Statement;
use sw_model::space::own_space;
use sw_protocol::payload::Payload;

fn members(confirm: &[&IdFp], remove: &[&IdFp]) -> Request {
    let ids = |all: &[&IdFp]| all.iter().map(|id| id.as_str().to_owned()).collect();
    Request::ProjectMembers {
        project: "p".into(),
        confirm: ids(confirm),
        remove: ids(remove),
    }
}

fn said_in(sent: &[u8]) -> Statement<[u8; 32], IdFp> {
    let Payload::Members(m) = support::device::signed(sent).1.payload else {
        unreachable!()
    };
    m.statement()
}

/// Each list says all this machine decided, so one admission the node has no room for would
/// make it refuse every removal after it.
#[tokio::test(flavor = "multi_thread")]
async fn an_admission_the_node_has_no_room_for_does_not_hold_up_removals() {
    let mut v = owner("room-node").await;
    let (bob, dave) = (person(0xB2).1, person(0xD4).1);
    v.tell(v.directory("p", &[]));
    v.stored(members(&[&bob], &[])).await.unwrap();
    let refused = v.answered(members(&[&dave], &[]), Some(27)).await;
    assert!(refused.unwrap_err().contains("StorageFull"));
    let removal = members(&[], &[&bob]);
    let home = v.home.clone();
    let asked = tokio::spawn(async move { ask(&home, removal, 30).await });
    let said = loop {
        let sent = v.sent_bytes(27).await;
        let said = said_in(&sent);
        if said.people[&bob].out_at > 0 {
            v.tell(sent.clone());
            v.tell(receipt(&sent, true));
            break said;
        }
    };
    assert!(!said.people.contains_key(&dave), "taken back");
    assert_eq!(asked.await.unwrap().unwrap()["members"], json!([]));
    let told = |l: &Value| l.to_string().contains("no room for more members");
    until(&v.home, 20, first_event(), told).await;
}

/// The first list says who is in: refused, it leaves the project as it was, and the next one
/// has to name everybody again.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_list_the_node_has_no_room_for_puts_nobody_out() {
    let mut v = owner("room-first").await;
    let (bob, carol) = (
        device(&issuer(), 0xB2, 0x72, 72),
        device(&issuer(), 0xC3, 0x73, 73),
    );
    v.tell(v.directory("p", &[&bob, &carol]));
    let first = members(&[&bob.id], &[&carol.id]);
    let (home, all) = (v.home.clone(), v.directory("p", &[&bob, &carol]));
    let asked = tokio::spawn(async move { ask(&home, first, 30).await });
    // The node lists them once more while Bob is trusted here, and only then has no room.
    let list = v.sent_bytes(27).await;
    v.tell(all.clone());
    v.tell(no_room_for(&list));
    assert!(asked.await.unwrap().unwrap_err().contains("StorageFull"));
    let gone = |l: &Value| l["projects"]["p"]["decisions"] == json!({});
    until(&v.home, 20, Request::ProjectList, gone).await;
    v.tell(all);
    let partly = ask(&v.home, members(&[&carol.id], &[]), 10).await;
    assert!(partly.unwrap_err().contains(bob.id.as_str()));
}

/// The first list was stored, and the owner decided again before hearing so. No room for the
/// second does not undo the first.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_the_node_has_outlives_the_refusal_of_the_next() {
    let mut v = owner("room-two").await;
    let (bob, dave) = (person(0xB2).1, person(0xD4).1);
    v.tell(v.directory("p", &[]));
    let home = v.home.clone();
    let ask_for = |who: &IdFp| {
        let (home, request) = (home.clone(), members(&[who], &[]));
        tokio::spawn(async move { ask(&home, request, 5).await })
    };
    let first = ask_for(&bob);
    let one = v.sent_bytes(27).await;
    let second = ask_for(&dave);
    let two = v.sent_bytes(27).await;
    v.tell(one);
    v.tell(no_room_for(&two));
    let _ = (first.await, second.await.unwrap().unwrap_err());
    let known = ask(&v.home, Request::ProjectList, 5).await.unwrap();
    let said = known["projects"]["p"]["decisions"].to_string();
    assert!(said.contains(bob.as_str()) && !said.contains(dave.as_str()));
}

/// The node said it stored the list that let Alice in, and the list never came back. Taking
/// her out is not forgotten when there is no room for the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_outlives_the_refusal_of_the_list_that_says_it() {
    let mut v = owner("room-out").await;
    let (alice, bob) = (person(0xA2).1, person(0xB2).1);
    v.tell(v.directory("p", &[]));
    let (home, first) = (v.home.clone(), members(&[&alice], &[]));
    let asked = tokio::spawn(async move { ask(&home, first, 30).await });
    let one = v.sent_bytes(27).await;
    v.tell(receipt(&one, true));
    asked.await.unwrap().unwrap();
    let both = members(&[&bob], &[&alice]);
    assert!(v.answered(both, Some(27)).await.is_err());
    let known = ask(&v.home, Request::ProjectList, 5).await.unwrap();
    let said = known["projects"]["p"]["decisions"].to_string();
    assert!(said.contains(alice.as_str()) && !said.contains(bob.as_str()));
}

/// Her phone took Eve out. Letting her in again is refused like any new admission.
#[tokio::test(flavor = "multi_thread")]
async fn letting_somebody_in_again_without_room_is_taken_back_too() {
    let mut v = owner("room-again").await;
    let phone = device(&issuer(), 0xA1, 0x63, 63);
    let (bob, eve) = (person(0xB2).1, person(0xEE).1);
    v.tell(v.directory("p", &[]));
    let (home, first) = (v.home.clone(), members(&[&bob, &eve], &[]));
    let asked = tokio::spawn(async move { ask(&home, first, 30).await });
    let one = v.sent_bytes(27).await;
    v.tell(one.clone());
    v.tell(receipt(&one, true));
    asked.await.unwrap().unwrap();
    v.tell(list(&phone, &[], 7, &[], &[&eve]));
    let phone_kid = data_encoding::HEXLOWER.encode(&phone.kid());
    let known = |l: &Value| l.to_string().contains(&phone_kid);
    until(&v.home, 20, Request::ProjectList, known).await;
    let (home, again) = (v.home.clone(), members(&[&eve], &[]));
    let asked = tokio::spawn(async move { ask(&home, again, 30).await });
    let two = v.sent_bytes(27).await;
    // The node answers the question for the directory first, with the lists it has.
    v.tell(one);
    v.tell(no_room_for(&two));
    assert!(asked.await.unwrap().unwrap_err().contains("StorageFull"));
    let done = v.stored(members(&[], &[&bob])).await.unwrap();
    assert_eq!(done["members"], json!([]));
}

fn first_event() -> Request {
    Request::PadWait {
        after: 0,
        max_wait_s: 5,
        agent: None,
    }
}

/// A thief fills the laptop's list with invented people, then lets Eve in without them. This
/// machine still reads what the laptop says, and tells of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_of_invented_people_does_not_hide_the_next_one() {
    let mut v = owner("room-here").await;
    let laptop = device(&issuer(), 0xA1, 0x63, 63);
    let (bob, eve) = (person(0xB2).1, person(0xEE).1);
    v.tell(v.directory(&own_space(&v.id), &[&laptop]));
    v.devices(2).await;
    v.tell(v.directory("p", &[]));
    v.stored(members(&[&bob], &[])).await.unwrap();
    let invented: Vec<IdFp> = (0..512u16)
        .map(|n| {
            let letter = |shift: u16| char::from(b'a' + u8::try_from(n >> shift & 15).unwrap());
            let text: String = [letter(0), letter(4), letter(8)].iter().collect();
            IdFp::parse(&format!("{text}{}", "z".repeat(13))).unwrap()
        })
        .collect();
    let invented: Vec<&IdFp> = invented.iter().collect();
    v.tell(list(&laptop, &[], 5, &[], &invented));
    v.tell(list(&laptop, &[], 6, &[&eve], &[]));
    // What it had honestly signed before arrives last.
    v.tell(list(&laptop, &[], 4, &[], &[&bob]));
    let now = |l: &Value| {
        let p = &l["projects"]["p"]["decisions"].to_string();
        p.contains(eve.as_str())
    };
    until(&v.home, 20, Request::ProjectList, now).await;
    let done = v.stored(members(&[&bob], &[])).await.unwrap();
    let mut both = [bob.as_str(), eve.as_str()];
    both.sort_unstable();
    assert_eq!(done["members"], json!(both));
    let held = ask(&v.home, Request::ProjectList, 10).await.unwrap();
    let laptops = data_encoding::HEXLOWER.encode(&laptop.kid());
    let laptops = &held["projects"]["p"]["decisions"][laptops]["people"];
    assert!(laptops.as_object().unwrap().len() <= 512, "it is bounded");
    let out = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: false,
    };
    let done = ask(&v.home, out, 10).await.unwrap();
    assert_eq!(done["only_it_had_let_in"]["p"], json!([eve.as_str()]));
}

/// A node that never shows the user's own machines cannot hide one whose list it relays.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_seen_only_by_its_list_can_be_signed_out() {
    let v = owner_untold("room-unseen").await;
    let laptop = device(&issuer(), 0xA1, 0x63, 63);
    let eve = person(0xEE).1;
    v.tell(list(&laptop, &[], 1, &[&eve], &[]));
    let known = |l: &Value| l.to_string().contains(eve.as_str());
    until(&v.home, 20, Request::ProjectList, known).await;
    let out = Request::DeviceSignOut {
        device: data_encoding::HEXLOWER.encode(&laptop.kid()),
        keep: false,
    };
    let done = ask(&v.home, out, 10).await.unwrap();
    assert_eq!(done["only_it_had_let_in"]["p"], json!([eve.as_str()]));
}
