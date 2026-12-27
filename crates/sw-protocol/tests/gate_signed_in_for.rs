#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a Device signed in for, read from its proof, and what a reader accepts from the app.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use sw_crypto::kid_of;
use sw_protocol::gate::{Refusal, SignedInFor, verify_proof, verify_sign_out};
use sw_protocol::payload::{Payload, SignOut};
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use sw_testkit::StandInIdentityPort as ID;
use sw_testkit::kat::Kat;
use sw_testkit::pad::{PadDevice, issuer};
use sw_testkit::sign_in_kat::{SignInKat, enrol_by_assertion};

const NOW: u64 = 1_795_000_000_000;

#[test]
fn a_proof_says_what_its_device_signed_in_for() {
    for what in [SignedInFor::Machine, SignedInFor::App] {
        let device = PadDevice::signed_in_for(what, 1, 11, 101, NOW);
        let bound = verify_proof(&device.proof, issuer().public_key(), &ID).unwrap();
        assert_eq!(bound.signed_in_for, what);
        assert_eq!(SignedInFor::of_accepted_enrol(&device.proof), Some(what));
        assert_eq!(SignedInFor::of(what.audience()), Some(what));
    }
    for other in ["", "SW-MCP", "sw-mcp ", "work.avarok.net"] {
        assert_eq!(SignedInFor::of(other), None, "{other:?}");
    }
}

#[test]
fn the_published_assertion_reads_as_a_machines() {
    let kat = Kat::parse(include_str!("../../../fixtures/sw-wire-kat.json")).unwrap();
    let si = SignInKat::parse(include_str!("../../../fixtures/sign-in-kat.json")).unwrap();
    let enrol = |blob: &[u8]| enrol_by_assertion(&kat, blob).to_bytes().unwrap();
    let read = |blob: &[u8]| SignedInFor::of_accepted_enrol(&enrol(blob));
    assert_eq!(read(&si.blob), Some(SignedInFor::Machine));
    for cut in 0..9 {
        assert_eq!(read(&si.blob[..cut]), None, "cut at {cut}");
    }
}

#[test]
fn a_reader_takes_a_sign_out_from_a_machine_and_not_from_the_app() {
    let target = PadDevice::new(1, 12, 102, NOW);
    let order = |by: &PadDevice| {
        let payload = Payload::SignOut(SignOut {
            kid: kid_of(target.sign.public_key()),
            target: Bytes(target.proof.clone()),
            proof: Bytes(by.proof.clone()),
        });
        let bytes = by.signed(payload, NOW, 60_000, 1);
        let message = SwMessage::from_bytes(&bytes).unwrap();
        verify_sign_out(&message, issuer().public_key(), &ID).map(|_| ())
    };
    let app = PadDevice::signed_in_for(SignedInFor::App, 1, 13, 103, NOW);
    assert_eq!(order(&app), Err(Refusal::WrongSigner));
    assert_eq!(order(&PadDevice::new(1, 13, 103, NOW)), Ok(()), "control");
}
