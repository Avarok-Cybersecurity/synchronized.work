#![allow(clippy::unwrap_used)] // tests fail loudly by design

//! A challenge that names the device, against the published known answer
//! (`fixtures/sign-in-v2-kat.json`), from the link to the request that completes it.

use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use serde_json::{Value, json};
use sw_client::sign_in::{SignInClient, challenge_link};
use sw_device::sign_in::{PendingSignIn, complete_request};
use sw_protocol::gate::SignedInFor;

fn kat() -> (Value, [u8; 32], String) {
    let j: Value =
        serde_json::from_str(include_str!("../../../fixtures/sign-in-v2-kat.json")).unwrap();
    let verifier = HEXLOWER
        .decode(j["verifier_hex"].as_str().unwrap().as_bytes())
        .unwrap();
    let device = j["device"].as_str().unwrap().to_owned();
    (j, verifier.try_into().unwrap(), device)
}

#[test]
fn the_challenge_its_words_and_the_link_are_the_published_ones() {
    let (j, verifier, device) = kat();
    let pending = PendingSignIn::naming(SignedInFor::App, verifier, &device).unwrap();
    assert_eq!(
        HEXLOWER.encode(&pending.challenge),
        j["challenge_hex"].as_str().unwrap()
    );
    assert_eq!(json!(pending.match_words()), j["match_words"]);
    let app = SignInClient {
        issuer: "work.avarok.net",
        client: "synchronized.work",
        return_url: "https://work.avarok.net/sign-in/code",
    };
    let link = challenge_link(&app, &pending.challenge, &[7; 16]).unwrap();
    let challenge = format!("&challenge={}&", j["challenge_b64url"].as_str().unwrap());
    assert!(link.contains(&challenge), "{link}");
}

#[test]
fn another_device_and_version_1_have_other_challenges() {
    let (j, verifier, _) = kat();
    let other = &j["must_fail"][0];
    let named = PendingSignIn::naming(
        SignedInFor::App,
        verifier,
        other["device"].as_str().unwrap(),
    );
    let one = PendingSignIn::new(SignedInFor::App, verifier);
    let seen = [named.unwrap().challenge, one.challenge].map(|c| HEXLOWER.encode(&c));
    assert_eq!(
        json!(seen),
        json!([other["challenge_hex"], j["must_fail"][1]["challenge_hex"]])
    );
}

#[test]
fn the_request_says_version_2_and_names_the_device() {
    let (_, verifier, device) = kat();
    let pending = PendingSignIn::naming(SignedInFor::App, verifier, &device).unwrap();
    let request = complete_request(&pending, "ztbnpg9a", &device).unwrap();
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({ "v": 2, "client": "synchronized.work", "code": "ZTBN-PG9A",
                "verifier": BASE64URL_NOPAD.encode(&verifier), "device": device })
    );
}

#[test]
fn a_label_no_length_can_say_is_refused() {
    assert!(PendingSignIn::naming(SignedInFor::App, [7; 32], &"x".repeat(65_536)).is_none());
}
