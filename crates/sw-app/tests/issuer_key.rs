//! The issuer's key in the module is the one `wrangler.toml` pins for the node.
#![allow(clippy::unwrap_used)] // tests fail loudly by design

use data_encoding::BASE64URL_NOPAD;
use sw_app::sign_in::{ISSUER, sign_in_config};

#[test]
fn the_app_and_the_node_take_sign_ins_from_the_same_key() {
    let node: toml::Table = include_str!("../../../wrangler.toml").parse().unwrap();
    let pinned = node["vars"]["SW_SIGN_IN_ISSUER_PK"].as_str().unwrap();
    for personal in [false, true] {
        let app = sign_in_config(personal).unwrap();
        assert_eq!(BASE64URL_NOPAD.encode(app.issuer_key.as_bytes()), pinned);
        assert_eq!(app.issuer, ISSUER);
    }
}

/// The two are told apart where a person lists their devices.
#[test]
fn an_app_added_for_oneself_has_a_name_of_its_own() {
    let name = |personal| sign_in_config(personal).unwrap().device_name;
    assert_eq!(
        (name(false).as_str(), name(true).as_str()),
        ("citadel-app", "citadel-app-me")
    );
}
