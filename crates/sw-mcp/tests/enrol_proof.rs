#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! A Device re-enrols when its stored proof no longer announces its keys, as after the move to
//! envelope version 2: the node would otherwise keep sealing to a key the Device cannot use.

mod support;

use sw_crypto::KemSecretKey;
use sw_mcp::daemon::now_ms;
use sw_mcp::home::write_private;
use sw_mcp::outbound::{Outbound, proof_is_current};
use sw_mcp::signin::sign_in_of;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::PadDevice;

#[test]
fn a_proof_is_current_only_for_the_keys_it_announces() {
    let d = PadDevice::new(1, 2, 77, 1_795_000_000_000);
    let (sign, seal) = (d.sign.public_key(), d.kem.encapsulation_key());
    assert!(
        proof_is_current(&d.proof, sign, seal),
        "control: its own keys"
    );
    let other = KemSecretKey::from_seed(&[9; 64]);
    assert!(!proof_is_current(&d.proof, sign, other.encapsulation_key()));
    assert!(!proof_is_current(b"not cbor", sign, seal));
}

#[tokio::test]
async fn an_enrolled_device_stays_signed_in_after_its_assertion_expires() {
    let (me, id) = support::pad_world::person(0xA1);
    let home = support::pad_world::home_for("expiry", &me).await;
    let keys = sw_mcp::store::load_keys(&home).unwrap();
    let year = 365 * 86_400_000;
    assert!(
        sign_in_of(&home, &keys, now_ms()).is_ok(),
        "control: still valid"
    );
    assert!(
        sign_in_of(&home, &keys, now_ms() + year).is_err(),
        "control: expired before it ever enrolled"
    );
    let blob = std::fs::read(home.assertion()).unwrap();
    let mut entropy = LabelledEntropy::new("expiry");
    let ek = keys.kem.encapsulation_key();
    let proof = Outbound::new(id, 7)
        .enrol(&keys.sign, ek, &blob, now_ms(), &mut entropy)
        .unwrap();
    write_private(&home.enrol_proof(), &proof).unwrap();
    assert!(sign_in_of(&home, &keys, now_ms() + year).is_ok());
}

/// A Device whose ENROL never reached the node believes it is enrolled. It finds out and
/// enrols again, instead of staying unable to send anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_the_node_does_not_list_enrols_again() {
    use support::pad_world::*;
    use sw_mcp::ipc::Request;

    let (port, core) = start_node(MemStore::default());
    let (me, id) = person(0xA1);
    let home = home_for("lost-enrol", &me).await;
    let keys = sw_mcp::store::load_keys(&home).unwrap();
    let blob = std::fs::read(home.assertion()).unwrap();
    let mut entropy = LabelledEntropy::new("lost");
    let ek = keys.kem.encapsulation_key();
    let lost = Outbound::new(id.clone(), 7)
        .enrol(&keys.sign, ek, &blob, now_ms(), &mut entropy)
        .unwrap();
    write_private(&home.enrol_proof(), &lost).unwrap();
    let _d = Running::start(&home, port);
    let listed = |v: &serde_json::Value| v["devices"].as_array().is_some_and(|d| d.len() == 1);
    until(&home, 120, Request::Devices, listed).await;
    assert_eq!(core.lock().unwrap().directory().endpoints_of(&id).len(), 1);
    // The proof others check its notes by is the one that was taken, not the lost one.
    assert_ne!(std::fs::read(home.enrol_proof()).unwrap(), lost);
    // An enrolled home that names no account is an older version's: it keeps that account.
    let account = std::fs::read_to_string(home.account()).unwrap();
    assert_eq!(
        account,
        support::device::config(port).legacy_username(&id).unwrap()
    );
}
