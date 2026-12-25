#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Signing a machine out when a thief or the node interferes. The daemon is the production one.

mod support;

use serde_json::json;
use support::dishonest::{bob, sign_out, sign_out_of};
use support::pad_sender::{Alice, device};
use support::pad_world::{ask, issuer};
use sw_mcp::ipc::Request;
use sw_model::space::own_space;
use sw_protocol::payload::Payload;

/// The thief enrolled at the account of the machine that signs it out.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_out_is_not_turned_on_the_machine_that_gives_it() {
    let mut v = bob("dis-turn").await;
    let thief = device(&issuer(), 0xB2, 0x72, v.cid);
    let laptop = device(&issuer(), 0xB2, 0x73, 73);
    v.tell(v.directory(&own_space(&v.id), &[&thief, &laptop]));
    v.devices(3).await;
    let out = Request::DeviceSignOut {
        device: data_encoding::HEXLOWER.encode(&thief.kid()),
        keep: false,
    };
    let done = v.stored(out).await.unwrap();
    assert_eq!(done["this_device"], json!(false));
    v.devices(2).await;
    assert!(v.home.assertion().exists(), "still signed in");
}

/// The thief is reported like any new machine, and gets nothing from this one.
#[tokio::test(flavor = "multi_thread")]
async fn a_thief_at_this_machines_account_is_told_of_and_not_written_to() {
    let mut v = bob("dis-same-cid").await;
    let thief = device(&issuer(), 0xB2, 0x72, v.cid);
    let laptop = device(&issuer(), 0xB2, 0x73, 73);
    let own = own_space(&v.id);
    let to = v.post(&own, v.directory(&own, &[&thief, &laptop])).await;
    assert_eq!(to.unwrap(), vec![73]);
    let wait = Request::PadWait {
        after: 0,
        max_wait_s: 5,
        agent: None,
    };
    let told = ask(&v.home, wait, 10).await.unwrap();
    assert_eq!(told["kind"], json!("device_added"));
    let shown = v.devices(3).await;
    let shown = shown["devices"].as_array().unwrap().iter();
    let here = shown.filter(|d| d["device_cid"] == json!(v.cid));
    assert_eq!(here.count(), 1, "the account is this machine's");
    let (phone, near) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x64, v.cid),
    );
    let to = v.post("p", v.directory("p", &[&phone, &near])).await;
    assert_eq!(to.unwrap(), vec![61], "nor to a colleague's there");
}

/// A full disk must not leave the user believing that a sign-out will last.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_out_that_cannot_be_saved_says_so() {
    let v = bob("dis-disk").await;
    let laptop = device(&issuer(), 0xB2, 0x73, 73);
    v.tell(v.directory(&own_space(&v.id), &[&laptop]));
    v.devices(2).await;
    std::fs::remove_file(v.home.projects()).unwrap();
    std::fs::create_dir(v.home.projects()).unwrap();
    let out = Request::DeviceSignOut {
        device: "laptop".into(),
        keep: false,
    };
    let said = ask(&v.home, out, 10).await.unwrap_err();
    assert!(said.contains("could not be saved"), "{said}");
    v.devices(1).await;
}

/// Only what the Person really has can be signed out, so nobody can be sent made-up ones.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_out_names_a_real_device_of_the_same_person() {
    let mut v = bob("dis-made-up").await;
    let (phone, desk) = (
        device(&issuer(), 0xA1, 0x61, 61),
        device(&issuer(), 0xA1, 0x63, 63),
    );
    let eve = device(&issuer(), 0xEE, 0x71, 71);
    let all = v.directory("p", &[&phone, &desk]);
    v.tell(sign_out_of(&desk, [7; 32], &phone.proof));
    v.tell(sign_out_of(&desk, phone.kid(), &eve.proof));
    v.tell(sign_out_of(&desk, eve.kid(), &eve.proof));
    let mut to = v.post("p", all.clone()).await.unwrap();
    to.sort();
    assert_eq!(to, vec![61, 63]);
    let held = std::fs::read_to_string(v.home.pad_state()).unwrap();
    assert!(!held.contains(&data_encoding::HEXLOWER.encode(&eve.kid())));
    v.tell(sign_out(&desk, &phone));
    assert_eq!(v.post("p", all).await.unwrap(), vec![63], "control");
}

/// The desk signed the laptop out and is signed out itself. Only the user knows whether the desk
/// was retired, so that its orders stand, or stolen: they are told, or they vouched for it.
#[tokio::test(flavor = "multi_thread")]
async fn the_orders_of_a_signed_out_machine_are_given_again_only_if_it_is_vouched_for() {
    for keep in [false, true] {
        let mut v = bob(&format!("dis-chain-{keep}")).await;
        let (laptop, desk) = (
            device(&issuer(), 0xB2, 0x73, 73),
            device(&issuer(), 0xB2, 0x74, 74),
        );
        v.tell(v.directory(&own_space(&v.id), &[&laptop, &desk]));
        v.devices(3).await;
        v.tell(sign_out(&desk, &laptop));
        v.devices(2).await;
        let hex = |d: &Alice| data_encoding::HEXLOWER.encode(&d.kid());
        let out = |device: String| Request::DeviceSignOut { device, keep };
        let done = ask(&v.home, out(hex(&desk)), 10).await.unwrap();
        let mut ordered = vec![v.sent(26).await];
        if keep {
            assert_eq!(done["it_had_signed_out"], json!([]));
        } else {
            assert_eq!(done["it_had_signed_out"], json!([hex(&laptop)]));
            ask(&v.home, out(hex(&laptop)), 10).await.unwrap();
        }
        while !orders(&ordered, &laptop) {
            ordered.push(v.sent(26).await);
            // The one for the desk is sent on until the node has it; no other comes unasked.
            assert!(ordered.len() < 5);
        }
        assert!(orders(&ordered, &desk));
    }
}

fn orders(sent: &[Payload], device: &Alice) -> bool {
    let kid = device.kid();
    sent.iter()
        .any(|p| matches!(p, Payload::SignOut(s) if s.kid == kid))
}

/// This machine heard first that the desk is out, and refuses what the desk had ordered.
#[tokio::test(flavor = "multi_thread")]
async fn the_refused_order_of_a_signed_out_machine_is_told() {
    let v = bob("dis-refused").await;
    let (laptop, desk) = (
        device(&issuer(), 0xB2, 0x73, 73),
        device(&issuer(), 0xB2, 0x74, 74),
    );
    v.tell(v.directory(&own_space(&v.id), &[&laptop, &desk]));
    v.devices(3).await;
    let key = data_encoding::HEXLOWER.encode(&desk.kid());
    let out = Request::DeviceSignOut {
        device: key,
        keep: false,
    };
    ask(&v.home, out, 10).await.unwrap();
    v.tell(sign_out(&desk, &laptop));
    let mut after = 0;
    let laptop = data_encoding::HEXLOWER.encode(&laptop.kid());
    loop {
        let wait = Request::PadWait {
            after,
            max_wait_s: 10,
            agent: None,
        };
        let told = ask(&v.home, wait, 15).await.unwrap();
        assert_ne!(told["timeout"], json!(true), "the user is told");
        if told["kind"] == json!("device_signed_out") && told.to_string().contains(&laptop) {
            break;
        }
        after = told["cursor"].as_u64().unwrap();
    }
    v.devices(2).await;
}

/// A machine its user signs out here and now does not wait for a node that says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_node_does_not_keep_this_machine_signed_in() {
    let v = bob("dis-self").await;
    v.tell(v.directory(&own_space(&v.id), &[]));
    v.devices(1).await;
    let out = Request::DeviceSignOut {
        device: "e2e".into(),
        keep: false,
    };
    let done = ask(&v.home, out, 60).await.unwrap();
    assert_eq!(done["this_device"], json!(true));
    assert!(!v.home.assertion().exists(), "erased");
}
