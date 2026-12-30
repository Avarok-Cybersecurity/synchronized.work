//! `POST /sign-in/complete`: the app inside Citadel Workspaces completes its sign-in here, and
//! this host asks the issuer for it (sign-in-with-citadel.md §1b). Pure: what is forwarded, and
//! which answers are given back; `relay_io` does the asking.
//!
//! Only a version 2 completion of this service's own client is forwarded. Its challenge names the
//! app's key, so the issuer's assertion is for that key whoever carries the request, and the app
//! checks it against the issuer's key it was built with. Nothing is logged or kept.

use serde::{Deserialize, Serialize};

pub const PATH: &str = "/sign-in/complete";
/// The one address a completion is sent to.
pub const ISSUER_URL: &str = "https://work.avarok.net/sign-in/complete";
pub const CLIENT: &str = "synchronized.work";
/// The issuer's own limit on a completion.
pub const REQUEST_MAX: usize = 2048;
/// An assertion is under 5.5 KiB, a third more in base64url.
pub const ANSWER_MAX: usize = 16 * 1024;
/// How long the issuer has to answer.
pub const WAIT_MS: u64 = 10_000;
/// The `[[ratelimits]]` binding in wrangler.toml: completions per address per minute.
pub const LIMITER: &str = "SIGN_IN_LIMITER";

/// `SignInCompleteRequest`: exactly these members, and what is sent is these written again.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Completion {
    v: u8,
    client: String,
    code: String,
    verifier: String,
    device: String,
}

/// Why this host answers without the issuer's words, as `{"error", "detail"}` with a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotJson,
    TooLarge,
    NotForwarded,
    TooMany,
    NoAnswer,
}

impl Refusal {
    pub fn status(self) -> u16 {
        match self {
            Self::NotJson => 415,
            Self::TooLarge => 413,
            Self::NotForwarded => 400,
            Self::TooMany => 429,
            Self::NoAnswer => 502,
        }
    }

    pub fn body(self) -> Vec<u8> {
        let (error, detail) = match self {
            Self::NotJson => ("malformed_request", "the body is JSON"),
            Self::TooLarge => ("malformed_request", "the body is too large"),
            Self::NotForwarded => (
                "malformed_request",
                "the body is {v: 2, client: \"synchronized.work\", code, verifier, device}",
            ),
            Self::TooMany => (
                "too_many",
                "too many sign-ins from this address in a minute",
            ),
            Self::NoAnswer => ("issuer_no_answer", "work.avarok.net did not answer"),
        };
        serde_json::json!({ "error": error, "detail": detail })
            .to_string()
            .into_bytes()
    }
}

pub fn is_json(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|t| {
        let kind = t.split(';').next().unwrap_or_default().trim();
        kind.eq_ignore_ascii_case("application/json")
    })
}

/// The request for the issuer, or why there is none.
pub fn forwardable(body: &[u8]) -> Result<Vec<u8>, Refusal> {
    if body.len() > REQUEST_MAX {
        return Err(Refusal::TooLarge);
    }
    let asked: Completion = serde_json::from_slice(body).map_err(|_| Refusal::NotForwarded)?;
    if asked.v != 2 || asked.client != CLIENT {
        return Err(Refusal::NotForwarded);
    }
    serde_json::to_vec(&asked).map_err(|_| Refusal::NotForwarded)
}

/// The issuer's answer as it is given back: its assertion (200) or its refusal (400), each one
/// JSON object. Anything else, a redirect among them, is no answer.
pub fn answered(status: u16, body: &[u8]) -> Result<u16, Refusal> {
    let object = serde_json::from_slice::<serde_json::Value>(body).is_ok_and(|v| v.is_object());
    match status {
        200 | 400 if object && body.len() <= ANSWER_MAX => Ok(status),
        _ => Err(Refusal::NoAnswer),
    }
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
