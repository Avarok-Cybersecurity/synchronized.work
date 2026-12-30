#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What is refused as a secret before it is sent, and the ordinary text beside it that is not.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use sw_model::secrets::resembles_secret;

/// Made up here, in parts, so that no scanner takes this file for a leak.
fn made(parts: &[&str]) -> String {
    parts.concat()
}

#[test]
fn the_usual_shapes_are_caught() {
    let words = "ridge velvet cactus orbit lemon tunnel gravel poem scout ivory matrix dune";
    for (text, says) in [
        (made(&["-----BEGIN ", "PRIVATE KEY-----"]), "key block"),
        (made(&["use gh", "p_16C7e42F292c69"]), "service's token"),
        (made(&["(sw", "i1.AAEC0wQFBgcICQ)"]), "invite"),
        (made(&["pass", "word=swordfish"]), "password"),
        (made(&["API_", "KEY: \"9f8a7b6c\""]), "password"),
        (made(&["x K7fQ2mZ9", "pL4vT8wR1nB6yH3s"]), "random"),
        (made(&["the code is K7QD", "-93FM."]), "sign-in"),
        (made(&["they are ", words]), "recovery words"),
    ] {
        let found = resembles_secret(&text);
        assert!(found.is_some_and(|f| f.contains(says)), "{text}: {found:?}");
    }
}

#[test]
fn ordinary_briefs_and_reports_pass() {
    for text in [
        "",
        "Run the GPU crate's tests; nvidia-smi says 2 of 4 busy. Touch nothing.",
        "crates/sw-mcp/tests/agents_named.rs:112 · fixed in 15dd8073f0a2b9c4d5e6f708192a3b4c5d6e7f80",
        "sha256 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
        "the token is refreshed by CitadelWorkspaceClientProvider2 in lib/sessions",
        "tokens used: 120000, password: never needed, secret = load_from_keychain",
        "needs a password I do not have; see ISO-8601 and PR AB12-CD34",
        "GITHUB_TOKEN=$TOKEN and password=<yours> are placeholders",
        "https://github.com/Avarok-Cybersecurity/synchronized.work/pull/33",
        "id 0a1b2c3d-4e5f-6071-8293-a4b5c6d7e8f9 from 2026-12-30T14:02:11Z",
        "what is known: these tests fail when both daemons start with stale state left over from before",
    ] {
        assert_eq!(resembles_secret(text), None, "{text}");
    }
}
