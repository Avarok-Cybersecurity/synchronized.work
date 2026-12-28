//! "Sign in with Citadel", MCP variant (owner decision D-B; `sign-in-with-citadel.md` §1, §3,
//! §4). Pure: the verifier arrives from the caller's entropy, the clock as `now_s`.
//!
//! 1. `start`: `challenge = SHA3-256(verifier)`; the short link (§9) carries the challenge and this
//!    machine's name, plus the three match words for the terminal.
//! 2. The person signs in on work.avarok.net and is shown a one-time code `XXXX-XXXX`.
//! 3. `complete_request`: `{v, client, code, verifier, device}` for `/sign-in/complete`.
//! 4. `accept`: the response's assertion must be the pinned issuer's, for `sw-mcp`, answering
//!    this challenge, unexpired, and naming this Device's signing key.

mod attempt;
mod device;
mod flow;
mod http;

pub use attempt::{LINKS, Next, TRIES_PER_LINK, after_refusal};
pub use device::{SignedIn, complete_here, sign_in_of};
pub use flow::{
    IssuerPort, IssuerReply, SignInError, complete_sign_in, issuer_key, load_assertion, pin_issuer,
};
pub use http::HttpIssuer;
pub use sw_device::sign_in::{
    AcceptError, AcceptedAssertion, CompleteRequest, CompleteResponse, PendingSignIn, accept,
    accept_blob, complete_request, refusal_reason,
};
pub use sw_device::{CODE_ALPHABET, CodeError, normalize_code};

use data_encoding::BASE64URL_NOPAD;
use serde::Serialize;
use sw_protocol::gate::SignedInFor;

/// This client's id in the issuer's allowlist; also the assertion's audience.
pub const CLIENT: &str = SignedInFor::Machine.audience();

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignInLink {
    pub url: String,
    /// The three words the page shows for the same challenge (contract §3).
    pub match_words: [&'static str; 3],
}

/// The short link (contract §9): the challenge, and `machine`, this Device's name, for the page to
/// show. It holds no secret, and as a fragment it reaches no server.
pub fn start(verifier: [u8; 32], issuer: &str, machine: &str) -> (PendingSignIn, SignInLink) {
    let pending = PendingSignIn::new(SignedInFor::Machine, verifier);
    let url = format!(
        "https://{issuer}/s#{}.{machine}",
        BASE64URL_NOPAD.encode(&pending.challenge)
    );
    let link = SignInLink {
        url,
        match_words: pending.match_words(),
    };
    (pending, link)
}
