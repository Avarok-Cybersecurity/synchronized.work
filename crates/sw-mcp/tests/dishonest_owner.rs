#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Who owns a project when somebody else says so, and a member whose machines are all signed
//! out. The daemon is the production one.

mod support;

use serde_json::{Value, json};
use support::dishonest::{Victim, bob, joined, list, sign_out};
use support::pad_sender::{Alice, device, note_in};
use support::pad_world::{ask, home_for, issuer, person, until};
use sw_mcp::daemon::now_ms;
use sw_mcp::ipc::Request;
use sw_protocol::invite::InviteCode;

#[tokio::test(flavor = "multi_thread")]
async fn an_invite_does_not_take_over_a_project_known_under_another_owner() {
    let mut v = bob("own-invite").await;
    let (alice, eve) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xEE, 0x71, 71),
    );
    let redeem = |owner: &Alice| {
        let code = InviteCode {
            project: "p".into(),
            owner: owner.id.clone(),
            name: "x".into(),
            exp: now_ms() + 3_600_000,
            token: [1; 32],
        };
        Request::InviteRedeem {
            code: code.encode().unwrap(),
            note: String::new(),
        }
    };
    // Here and now: the node is not even asked.
    let refused = ask(&v.home, redeem(&eve), 10).await.unwrap_err();
    assert!(refused.contains("another owner"), "{refused}");
    v.stored(redeem(&alice)).await.expect("control: hers again");
    let all = v.directory("p", &[&alice, &eve]);
    assert_eq!(v.post("p", all).await.unwrap(), vec![61]);
}

/// The stolen Device told this one a false owner before it was signed out.
#[tokio::test(flavor = "multi_thread")]
async fn a_false_owner_goes_with_the_thief_who_named_them() {
    let (identity, id) = person(0xB2);
    let home = home_for("own-false", &identity).await;
    let mut v = Victim::start(home, id).await;
    let (stolen, desk) = (
        device(&issuer(), 0xB2, 0x72, 72),
        device(&issuer(), 0xB2, 0x73, 73),
    );
    let (alice, eve) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xEE, 0x71, 71),
    );
    let all = v.directory("p", &[&alice, &eve]);
    v.tell(v.directory(&sw_model::space::own_space(&v.id), &[]));
    v.devices(1).await;
    v.tell(joined(&stolen, &eve.id));
    let to = v.post("p", all.clone()).await.unwrap();
    assert_eq!(to, vec![71], "control: it was mine");
    // The node lists no such Device: this one saw it sign.
    v.devices(2).await;
    v.tell(sign_out(&desk, &stolen));
    assert!(v.post("p", all.clone()).await.is_err(), "nobody's word");
    v.tell(joined(&desk, &alice.id));
    assert_eq!(v.post("p", all).await.unwrap(), vec![61]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_say_who_the_owner_is() {
    let (identity, id) = person(0xB2);
    let home = home_for("own-said", &identity).await;
    let mut v = Victim::start(home, id).await;
    let (stolen, desk) = (
        device(&issuer(), 0xB2, 0x72, 72),
        device(&issuer(), 0xB2, 0x73, 73),
    );
    let alice = device(&issuer(), 0xA1, 0x61, 61);
    let all = v.directory("p", &[&alice]);
    v.tell(joined(&stolen, &alice.id));
    v.post("p", all.clone()).await.unwrap();
    v.tell(sign_out(&desk, &stolen));
    assert!(v.post("p", all.clone()).await.is_err(), "control");
    let owner = Request::ProjectOwner {
        project: "p".into(),
        owner: alice.id.as_str().into(),
    };
    ask(&v.home, owner, 5).await.unwrap();
    assert_eq!(v.post("p", all).await.unwrap(), vec![61]);
}

/// Before the owner signs any list, a note from a person only the node vouches for says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_strangers_note_is_not_shown_as_a_members() {
    let v = bob("own-stranger").await;
    let (alice, eve) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xEE, 0x71, 71),
    );
    v.tell(note_in("p", &eve, None, v.cid, &v.ek, 7));
    v.tell(note_in("p", &alice, None, v.cid, &v.ek, 8));
    let two = |i: &Value| i["pending"].as_array().unwrap().len() == 2;
    let got = until(&v.home, 20, Request::PadInbox { project: None }, two).await;
    let (hers, control) = (&got["pending"][0], &got["pending"][1]);
    assert_eq!(hers["confirmed_member"], json!(false));
    let frame = hers["frame"].as_str().unwrap();
    assert!(frame.contains("only the node says"), "{frame}");
    assert_eq!(control["confirmed_member"], json!(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_who_signed_out_everywhere_does_not_stop_the_others_notes() {
    let mut v = bob("own-none").await;
    let (alice, eve) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xEE, 0x71, 71),
    );
    let me = v.id.clone();
    v.tell(list(&alice, &[], 1, &[&me, &eve.id], &[]));
    v.tell(sign_out(&eve, &eve));
    let all = v.directory("p", &[&alice, &eve]);
    assert_eq!(v.post("p", all).await.unwrap(), vec![61]);
}
