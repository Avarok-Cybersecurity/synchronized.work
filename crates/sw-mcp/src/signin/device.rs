//! Finishing a sign-in on this Device, for the MCP tool and the `sw-mcp sign-in` command alike:
//! the code goes to the pinned issuer over HTTPS, the assertion is checked and stored, and the
//! daemon is told to read it.

use serde_json::{Value, json};

use super::{
    AcceptedAssertion, HttpIssuer, PendingSignIn, SignInError, complete_sign_in, load_assertion,
};
use crate::config::Config;
use crate::home::{Home, read_private};
use crate::ipc::{Request, call_async};
use crate::keys::DeviceKeys;
use crate::outbound::enrolled_at_ms;

/// This Device's sign-in. The assertion is a ticket for enrolling, not a lease: a Device whose
/// current keys enrolled while it was valid stays signed in until it is signed out.
pub fn sign_in_of(
    home: &Home,
    keys: &DeviceKeys,
    now_ms: u64,
) -> Result<AcceptedAssertion, SignInError> {
    let proof = read_private(&home.enrol_proof()).map_err(|e| SignInError::Store(e.to_string()))?;
    let enrolled = proof
        .and_then(|p| enrolled_at_ms(&p, keys.sign.public_key(), keys.kem.encapsulation_key()));
    load_assertion(home, enrolled.unwrap_or(now_ms) / 1000)
}

pub async fn complete_here(
    home: &Home,
    config: &Config,
    pending: &PendingSignIn,
    code: &str,
) -> Result<Value, String> {
    // The first sign-in on a machine may come before its daemon ever ran.
    home.ensure_layout().map_err(|e| e.to_string())?;
    let keys = crate::store::load_or_create_keys(home, &mut crate::adapters::OsEntropy)?;
    let device = keys.device_label(&config.device_slug);
    let issuer = &config.sign_in_issuer;
    let port = HttpIssuer::new(issuer, citadel_identity::WELL_KNOWN_FETCH_TIMEOUT_S)?;
    let now_s = crate::daemon::now_ms() / 1000;
    let accepted = complete_sign_in(&port, home, pending, code, &device, issuer, now_s)
        .await
        .map_err(|e| e.to_string())?;
    let reloaded = call_async(home.ipc().clone(), Request::Reload, 0).await;
    Ok(
        json!({ "signed_in": true, "device": accepted.device, "assertion_exp_s": accepted.exp_s,
        "daemon": reloaded.unwrap_or_else(|e| json!({ "not_reloaded": e })) }),
    )
}
