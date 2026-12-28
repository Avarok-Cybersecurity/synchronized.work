//! The reader's gate for what the node relays between Devices (types 18, 19, 25–28). A reader trusts nothing the node says about
//! keys: each message carries its sender Device's ENROL-by-assertion, whose assertion the
//! pinned issuer signed, and the message is verified against that Device alone.

use sw_crypto::kid_of;
use sw_model::{Cid, EndpointKind, IdFp};

use super::checks::enrolling_endpoint;
use super::{KeyDirectory, KeyEntry, KeyRole, Refusal, SignedInFor, Verified, Verifier, verify};
use crate::body::Body;
use crate::payload::{EnrolOp, Joined, Members, Payload};
use crate::ports::IdentityPort;
use crate::replay::ReplayGuard;
use crate::signed::{SwMessage, signed_message};

/// A Device whose keys an issuer-signed assertion binds to a Person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundDevice {
    pub id_fp: IdFp,
    pub cid: Cid,
    /// The Device's own name (its slug), as the issuer signed it.
    pub name: String,
    pub signed_in_for: SignedInFor,
    pub sign_pk: Vec<u8>,
    /// ML-KEM-1024 encapsulation key.
    pub seal_pk: Vec<u8>,
    /// The ENROL all this was read from.
    pub proof: Vec<u8>,
}

/// Verifies a Device's ENROL by assertion as a proof of its keys. The assertion is judged
/// at the ENROL's own `iat`: it had to be valid when the Device enrolled; removing a Device
/// later is `REVOKE`'s job, not expiry's.
pub fn verify_proof(
    bytes: &[u8],
    sign_in_issuer: &[u8],
    identity: &dyn IdentityPort,
) -> Result<BoundDevice, Refusal> {
    let Ok(SwMessage::Signed { typ: 11, signed }) = SwMessage::from_bytes(bytes) else {
        return Err(Refusal::BadProof);
    };
    let at = Body::from_bytes(&signed.body.0).map_err(|_| Refusal::BadProof)?;
    let verifier = Verifier::Node {
        session_cid: at.from,
        sign_in_issuer,
    };
    let message = signed_message(&signed.body.0);
    let (body, claims) = enrolling_endpoint(&signed, &message, verifier, identity, at.iat)?;
    let Payload::Enrol(e) = body.payload else {
        return Err(Refusal::BadProof);
    };
    let claims = claims.ok_or(Refusal::BadProof)?;
    let signed_in_for = SignedInFor::of(&claims.aud).ok_or(Refusal::BadProof)?;
    let (name, _) = claims.device.split_once('#').ok_or(Refusal::BadProof)?;
    match (e.op, e.kind, e.pubkeys, e.endpoint_cid) {
        (EnrolOp::Enrol, Some(EndpointKind::Device), Some(keys), Some(cid)) => {
            let seal_pk = keys.seal.ok_or(Refusal::BadProof)?.0;
            Ok(BoundDevice {
                id_fp: body.iss,
                cid,
                name: name.to_owned(),
                signed_in_for,
                sign_pk: keys.sign.0,
                seal_pk,
                proof: bytes.to_vec(),
            })
        }
        _ => Err(Refusal::BadProof),
    }
}

struct OneDevice(KeyEntry);

impl KeyDirectory for OneDevice {
    fn key(&self, kid: &sw_crypto::Kid) -> Option<KeyEntry> {
        (kid_of(&self.0.public_key) == *kid).then(|| self.0.clone())
    }
}

/// The proof a relayed message carries, before anything is verified.
fn carried_proof(message: &SwMessage) -> Result<Vec<u8>, Refusal> {
    let SwMessage::Signed { signed, .. } = message else {
        return Err(Refusal::TypMismatch);
    };
    Body::from_bytes(&signed.body.0)?
        .payload
        .carried_proof()
        .map(|p| p.0.clone())
        .ok_or(Refusal::TypMismatch)
}

/// Verifies a relayed 18, 19 or 25 end to end: its proof, then the shared gate against the one
/// Device that proof binds (signature, `iss`, `from`, audience, lifetime, time). Replay is
/// the caller's: a reader de-duplicates by `signal_id` until `exp`.
pub fn verify_pad(
    message: &SwMessage,
    sign_in_issuer: &[u8],
    identity: &dyn IdentityPort,
    now_ms: u64,
) -> Result<(Verified, BoundDevice), Refusal> {
    let device = verify_proof(&carried_proof(message)?, sign_in_issuer, identity)?;
    let directory = OneDevice(KeyEntry {
        public_key: device.sign_pk.clone(),
        owner: device.id_fp.clone(),
        role: KeyRole::Endpoint {
            cid: device.cid,
            kind: EndpointKind::Device,
        },
    });
    let mut replay = ReplayGuard::empty();
    let verified = verify(
        message,
        &directory,
        identity,
        &mut replay,
        Verifier::Reader,
        now_ms,
    )?;
    Ok((verified, device))
}

/// Verifies a relayed 26, now or much later: a sign-out is final, so it is judged at its own
/// `iat`. Answers the Device that signed it and the one it removes, both of one Person.
pub fn verify_sign_out(
    message: &SwMessage,
    sign_in_issuer: &[u8],
    identity: &dyn IdentityPort,
) -> Result<(BoundDevice, BoundDevice), Refusal> {
    let (v, by) = verify_final(message, sign_in_issuer, identity)?;
    match v.body.payload {
        Payload::SignOut(s) => {
            let target = verify_proof(&s.target.0, sign_in_issuer, identity)?;
            if target.id_fp != by.id_fp || kid_of(&target.sign_pk) != s.kid {
                return Err(Refusal::BadProof);
            }
            Ok((by, target))
        }
        _ => Err(Refusal::TypMismatch),
    }
}

/// A verified member list, and when its owner signed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedMembers {
    pub by: BoundDevice,
    pub list: Members,
    pub iat: u64,
}

/// Verifies a relayed 27, judged at its own `iat` too: a list holds until the next one.
pub fn verify_members(
    message: &SwMessage,
    sign_in_issuer: &[u8],
    identity: &dyn IdentityPort,
) -> Result<SignedMembers, Refusal> {
    let (v, by) = verify_final(message, sign_in_issuer, identity)?;
    match v.body.payload {
        Payload::Members(list) => Ok(SignedMembers {
            by,
            list,
            iat: v.body.iat,
        }),
        _ => Err(Refusal::TypMismatch),
    }
}

/// Verifies a relayed 28 the same way.
pub fn verify_joined(
    message: &SwMessage,
    sign_in_issuer: &[u8],
    identity: &dyn IdentityPort,
) -> Result<(BoundDevice, Joined), Refusal> {
    let (v, by) = verify_final(message, sign_in_issuer, identity)?;
    match v.body.payload {
        Payload::Joined(j) => Ok((by, j)),
        _ => Err(Refusal::TypMismatch),
    }
}

/// What stays true however old it is, verified at the time it was signed. Each such statement
/// changes who may do what, so none is accepted from a Device signed in for the app.
fn verify_final(
    message: &SwMessage,
    sign_in_issuer: &[u8],
    identity: &dyn IdentityPort,
) -> Result<(Verified, BoundDevice), Refusal> {
    let SwMessage::Signed { signed, .. } = message else {
        return Err(Refusal::TypMismatch);
    };
    let at = Body::from_bytes(&signed.body.0)?.iat;
    let (verified, by) = verify_pad(message, sign_in_issuer, identity, at)?;
    match by.signed_in_for {
        SignedInFor::Machine => Ok((verified, by)),
        SignedInFor::App => Err(Refusal::WrongSigner),
    }
}
