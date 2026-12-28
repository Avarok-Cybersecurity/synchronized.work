//! `sw_protocol::ports::IdentityPort` over the portable identity crate.

use citadel_identity::{MlDsa65Pk, fingerprint};
use sw_model::IdFp;
use sw_protocol::ports::{IdentityError, IdentityPort, SignInClaims};

/// `citadel-identity` behind `IdentityPort`: the fingerprint, signature and assertion formulas
/// live there once (SSOT).
#[derive(Debug, Clone, Copy)]
pub struct CitadelIdentity;

fn pk(bytes: &[u8]) -> Result<MlDsa65Pk, IdentityError> {
    MlDsa65Pk::from_bytes(bytes).map_err(|_| IdentityError::Malformed)
}

impl IdentityPort for CitadelIdentity {
    fn id_fp(&self, public_key: &[u8]) -> Result<IdFp, IdentityError> {
        IdFp::parse(&fingerprint(&pk(public_key)?)).map_err(|_| IdentityError::Malformed)
    }

    fn verify(&self, public_key: &[u8], message: &[u8], sig: &[u8]) -> Result<(), IdentityError> {
        pk(public_key)?;
        sw_crypto::verify_signature(public_key, message, sig)
            .map_err(|_| IdentityError::BadSignature)
    }

    /// The port leaves expiry to its caller (the node's gate compares `exp_s` with its own
    /// clock), so the crate's expiry check runs here against the epoch, which no issued
    /// assertion predates.
    fn open_assertion(&self, blob: &[u8], issuer: &[u8]) -> Result<SignInClaims, IdentityError> {
        let opened = citadel_identity::open_assertion(blob, &pk(issuer)?, 0)
            .map_err(|_| IdentityError::BadSignature)?;
        Ok(SignInClaims {
            identity: opened.identity.as_bytes().to_vec(),
            device: opened.device,
            aud: opened.aud,
            exp_s: opened.exp_s,
        })
    }
}
