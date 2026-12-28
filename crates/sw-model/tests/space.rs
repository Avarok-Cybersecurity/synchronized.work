#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use sw_model::IdFp;
use sw_model::space::{is_reserved, own_space, owner_of};

#[test]
fn a_private_space_names_its_person_and_nothing_else_does() {
    let p = IdFp::parse("abcdefghijklmnop").unwrap();
    assert_eq!(owner_of(&own_space(&p)), Some(p.clone()));
    assert!(is_reserved(&own_space(&p)));
    for other in ["p1", p.as_str(), "own.x", "own.ABCDEFGHIJKLMNOP"] {
        assert_eq!(owner_of(other), None, "{other}");
    }
    assert!(
        !is_reserved("0123456789abcdef0123456789abcdef"),
        "control: an ordinary project id"
    );
}
