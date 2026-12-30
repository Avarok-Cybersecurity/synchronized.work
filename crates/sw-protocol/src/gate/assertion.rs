//! `ENROL` by assertion (sign-in-with-citadel §6): the node accepts a self-signed enrol only
//! if work.avarok.net's pinned server key issued an unexpired assertion, for `sw-mcp` or
//! `synchronized.work`, that binds this very signing key to the Person named by `iss`.

use data_encoding::BASE64URL_NOPAD;
use sw_crypto::kid_of;
use sw_model::IdFp;

use super::Refusal;
use crate::body::Body;
use crate::payload::Payload;
use crate::ports::{IdentityPort, SignInClaims};
use crate::signed::SwMessage;

/// What a Device signed in for: the audience of the assertion that enrols it. No other
/// audience may enrol an Endpoint here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedInFor {
    /// `sw-mcp`: one of the Person's machines.
    Machine,
    /// `synchronized.work`: the app, which reads along and writes notes.
    App,
}

impl SignedInFor {
    pub const fn audience(self) -> &'static str {
        match self {
            Self::Machine => "sw-mcp",
            Self::App => "synchronized.work",
        }
    }

    pub fn of(audience: &str) -> Option<Self> {
        [Self::Machine, Self::App]
            .into_iter()
            .find(|k| k.audience() == audience)
    }

    /// What the ENROL by assertion in `enrol` says it is for. For one that [`super::verify`]
    /// accepted before: nothing is verified again, and the issuer's key is not needed.
    pub fn of_accepted_enrol(enrol: &[u8]) -> Option<Self> {
        let SwMessage::Signed { typ: 11, signed } = SwMessage::from_bytes(enrol).ok()? else {
            return None;
        };
        let Payload::Enrol(e) = Body::from_bytes(&signed.body.0).ok()?.payload else {
            return None;
        };
        // sign-in-with-citadel §6: 0x01 ‖ u16be(len aud) ‖ aud ‖ …
        let blob = e.assertion?.0;
        let (head, rest) = blob.split_first_chunk::<3>()?;
        let len = usize::from(u16::from_be_bytes([head[1], head[2]]));
        Self::of(std::str::from_utf8(rest.get(..len)?).ok()?)
    }
}

const DEVICE_SLUG_MAX: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertionRefusal {
    /// Malformed, or not signed by the pinned issuer key.
    Invalid,
    WrongAudience,
    Expired,
    /// `device` is not `<slug>#<base64url(SHA3-256(pubkeys.sign))>`.
    WrongDevice,
}

pub(super) fn check_sign_in(
    blob: &[u8],
    issuer: &[u8],
    sign_pk: &[u8],
    iss: &IdFp,
    identity: &dyn IdentityPort,
    now_ms: u64,
) -> Result<SignInClaims, Refusal> {
    let refuse = |r| Err(Refusal::Assertion(r));
    let Ok(claims) = identity.open_assertion(blob, issuer) else {
        return refuse(AssertionRefusal::Invalid);
    };
    if SignedInFor::of(&claims.aud).is_none() {
        return refuse(AssertionRefusal::WrongAudience);
    }
    if now_ms / 1000 >= claims.exp_s {
        return refuse(AssertionRefusal::Expired);
    }
    if !device_names_key(&claims.device, sign_pk) {
        return refuse(AssertionRefusal::WrongDevice);
    }
    let fp = identity
        .id_fp(&claims.identity)
        .map_err(|_| Refusal::IssuerMismatch)?;
    if fp != *iss {
        return Err(Refusal::IssuerMismatch);
    }
    Ok(claims)
}

fn device_names_key(device: &str, sign_pk: &[u8]) -> bool {
    let Some((slug, kid)) = device.split_once('#') else {
        return false;
    };
    let slug_ok = (1..=DEVICE_SLUG_MAX).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    slug_ok && kid == BASE64URL_NOPAD.encode(&kid_of(sign_pk))
}
