//! The issuer's key, pinned the first time its `/.well-known/citadel` is read: a changed key or
//! an older document is refused after that.

use ciborium::value::Value;
use citadel_identity::{
    CanonicalDomain, MlDsa65Pk, WellKnownError, check_against_pin, parse_well_known,
};
use sw_protocol::{WireError, cbor};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuerPin {
    pub key: MlDsa65Pk,
    pub issued_at_s: u64,
}

impl IssuerPin {
    /// The pin `document` makes of `domain`'s key, checked against the one `held` so far.
    pub fn take(
        document: &[u8],
        domain: &CanonicalDomain,
        held: Option<&Self>,
    ) -> Result<Self, WellKnownError> {
        let doc = parse_well_known(document, domain)?;
        if let Some(pin) = held {
            check_against_pin(&doc, &pin.key, pin.issued_at_s)?;
        }
        Ok(Self {
            key: doc.server_key,
            issued_at_s: doc.issued_at_s,
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, WireError> {
        cbor::encode(&Value::Map(vec![
            (1u8.into(), Value::Bytes(self.key.as_bytes().to_vec())),
            (2u8.into(), Value::from(self.issued_at_s)),
        ]))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        const BAD: &str = "is not {pk, issued_at}";
        let Ok(Value::Map(fields)) = cbor::decode(bytes) else {
            return Err(BAD);
        };
        let [(_, Value::Bytes(key)), (_, Value::Integer(at))] = fields.as_slice() else {
            return Err(BAD);
        };
        Ok(Self {
            key: MlDsa65Pk::from_bytes(key).map_err(|_| BAD)?,
            issued_at_s: u64::try_from(*at).map_err(|_| BAD)?,
        })
    }
}
