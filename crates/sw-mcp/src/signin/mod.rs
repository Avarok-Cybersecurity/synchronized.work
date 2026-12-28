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
mod code;
mod device;
mod flow;
mod http;

pub use attempt::{LINKS, Next, TRIES_PER_LINK, after_refusal};
pub use code::{CODE_ALPHABET, CodeError, normalize_code};
pub use device::{SignedIn, complete_here, sign_in_of};
pub use flow::{
    IssuerPort, IssuerReply, SignInError, complete_sign_in, issuer_key, load_assertion, pin_issuer,
};
pub use http::HttpIssuer;

use citadel_identity::{AssertionError, MlDsa65Pk, match_phrase, verify_assertion};
use data_encoding::BASE64URL_NOPAD;
use serde::{Deserialize, Serialize};
use sw_crypto::sha3_256;
use zeroize::Zeroizing;

/// This client's id in the issuer's allowlist; also the assertion's audience.
pub const CLIENT: &str = sw_protocol::gate::SignedInFor::Machine.audience();

/// A sign-in in progress. The verifier lives only here, in memory.
pub struct PendingSignIn {
    verifier: Zeroizing<[u8; 32]>,
    pub challenge: [u8; 32],
}

impl std::fmt::Debug for PendingSignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingSignIn")
            .field("challenge", &BASE64URL_NOPAD.encode(&self.challenge))
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignInLink {
    pub url: String,
    /// The three words the page shows for the same challenge (contract §3).
    pub match_words: [&'static str; 3],
}

/// The short link (contract §9): the challenge, and `machine`, this Device's name, for the page to
/// show. It holds no secret, and as a fragment it reaches no server.
pub fn start(verifier: [u8; 32], issuer: &str, machine: &str) -> (PendingSignIn, SignInLink) {
    let challenge = sha3_256(&verifier);
    let url = format!(
        "https://{issuer}/s#{}.{machine}",
        BASE64URL_NOPAD.encode(&challenge)
    );
    let pending = PendingSignIn {
        verifier: Zeroizing::new(verifier),
        challenge,
    };
    let link = SignInLink {
        url,
        match_words: match_phrase(&challenge),
    };
    (pending, link)
}

/// `SignInCompleteRequest` (schema): exactly these five members.
#[derive(Debug, Serialize)]
pub struct CompleteRequest {
    pub v: u8,
    pub client: &'static str,
    pub code: String,
    pub verifier: String,
    pub device: String,
}

pub fn complete_request(
    pending: &PendingSignIn,
    code: &str,
    device: &str,
) -> Result<CompleteRequest, CodeError> {
    Ok(CompleteRequest {
        v: 1,
        client: CLIENT,
        code: normalize_code(code)?,
        verifier: BASE64URL_NOPAD.encode(pending.verifier.as_ref()),
        device: device.to_owned(),
    })
}

/// `SignInCompleteResponse` (schema): exactly these three members.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteResponse {
    pub v: u8,
    pub issuer: String,
    pub assertion: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptError {
    Response(String),
    WrongIssuer {
        expected: String,
        found: String,
    },
    Assertion(AssertionError),
    /// The assertion binds another key than this Device's.
    WrongDevice {
        expected: String,
        found: String,
    },
}

/// What the MCP keeps: the blob (for `ENROL` by assertion) and the fields it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedAssertion {
    pub blob: Vec<u8>,
    pub identity_pk: Vec<u8>,
    pub device: String,
    pub exp_s: u64,
}

/// Verifies a `/sign-in/complete` answer for `pending` (contract §1 step 5).
pub fn accept(
    pending: &PendingSignIn,
    body: &[u8],
    issuer: &str,
    issuer_pk: &MlDsa65Pk,
    device: &str,
    now_s: u64,
) -> Result<AcceptedAssertion, AcceptError> {
    let response: CompleteResponse =
        serde_json::from_slice(body).map_err(|e| AcceptError::Response(e.to_string()))?;
    if response.v != 1 {
        return Err(AcceptError::Response(format!("version {}", response.v)));
    }
    if response.issuer != issuer {
        return Err(AcceptError::WrongIssuer {
            expected: issuer.into(),
            found: response.issuer,
        });
    }
    let blob = BASE64URL_NOPAD
        .decode(response.assertion.as_bytes())
        .map_err(|e| AcceptError::Response(e.to_string()))?;
    accept_blob(pending, blob, issuer_pk, device, now_s)
}

/// The assertion checks alone: issuer signature, audience `sw-mcp`, nonce = this challenge,
/// expiry, and `device` = this Device's label.
pub fn accept_blob(
    pending: &PendingSignIn,
    blob: Vec<u8>,
    issuer_pk: &MlDsa65Pk,
    device: &str,
    now_s: u64,
) -> Result<AcceptedAssertion, AcceptError> {
    let a = verify_assertion(&blob, issuer_pk, CLIENT, &pending.challenge, now_s)
        .map_err(AcceptError::Assertion)?;
    if a.device != device {
        return Err(AcceptError::WrongDevice {
            expected: device.into(),
            found: a.device,
        });
    }
    Ok(AcceptedAssertion {
        identity_pk: a.identity.as_bytes().to_vec(),
        device: a.device,
        exp_s: a.exp_s,
        blob,
    })
}
