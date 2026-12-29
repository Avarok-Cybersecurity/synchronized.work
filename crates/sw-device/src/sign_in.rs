//! The second half of "Sign in with Citadel" (`sign-in-with-citadel.md` §1, §3, §4), pure: the
//! one-time code goes out with the verifier, and what comes back must be the pinned issuer's
//! assertion, for this client, answering this challenge, unexpired and naming this Device's key.

use citadel_identity::{AssertionError, MlDsa65Pk, match_phrase, verify_assertion};
use data_encoding::BASE64URL_NOPAD;
use serde::{Deserialize, Serialize};
use sw_crypto::sha3_256;
use sw_protocol::gate::SignedInFor;
use zeroize::Zeroizing;

use crate::{CodeError, normalize_code};

/// Before the verifier and the device in a version 2 challenge (contract §1b).
const CHALLENGE_V2: &[u8] = b"citadel-sign-in-challenge-v2\0";

/// A sign-in in progress. The verifier lives only here, in memory.
pub struct PendingSignIn {
    what: SignedInFor,
    /// Of its `CompleteRequest`.
    v: u8,
    verifier: Zeroizing<[u8; 32]>,
    pub challenge: [u8; 32],
}

impl PendingSignIn {
    /// `verifier` is 32 fresh random bytes; its hash is what the sign-in page is shown.
    pub fn new(what: SignedInFor, verifier: [u8; 32]) -> Self {
        Self {
            what,
            v: 1,
            challenge: sha3_256(&verifier),
            verifier: Zeroizing::new(verifier),
        }
    }

    /// A sign-in whose challenge names `device`: its code signs for that label and no other,
    /// whoever carries the request to the issuer (contract §1b). `None`: the label is too long.
    pub fn naming(what: SignedInFor, verifier: [u8; 32], device: &str) -> Option<Self> {
        let len = u16::try_from(device.len()).ok()?.to_be_bytes();
        let input = [CHALLENGE_V2, &verifier, &len, device.as_bytes()].concat();
        Some(Self {
            what,
            v: 2,
            challenge: sha3_256(&input),
            verifier: Zeroizing::new(verifier),
        })
    }

    /// The three words the page shows for the same challenge (contract §3).
    pub fn match_words(&self) -> [&'static str; 3] {
        match_phrase(&self.challenge)
    }

    pub fn verifier(&self) -> &[u8; 32] {
        &self.verifier
    }
}

impl std::fmt::Debug for PendingSignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingSignIn")
            .field("challenge", &BASE64URL_NOPAD.encode(&self.challenge))
            .finish_non_exhaustive()
    }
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
        v: pending.v,
        client: pending.what.audience(),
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
    let a = verify_assertion(
        &blob,
        issuer_pk,
        pending.what.audience(),
        &pending.challenge,
        now_s,
    )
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

/// Bytes a refusal body may show, after which it is cut (it is the issuer's text).
const REASON_BYTES: usize = 120;

/// The issuer's reason code from its `{"error", "detail"}`, or as much of another body as fits.
pub fn refusal_reason(body: &[u8]) -> String {
    let code = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(str::to_owned));
    let text = code.unwrap_or_else(|| String::from_utf8_lossy(body).into_owned());
    text.chars()
        .filter(|c| !c.is_control())
        .take(REASON_BYTES)
        .collect()
}
