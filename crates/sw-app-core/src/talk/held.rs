//! What makes this app a Device, as it is kept on the member's own computer: its two keys, the
//! issuer that vouches for them, the sign-in assertion, and the enrolment once the node has it.

use ciborium::value::Value;
use citadel_identity::{MlDsa65Pk, open_assertion};
use sw_crypto::{KEM_SEED_LEN, KemSecretKey, SIGN_SEED_LEN, SigningKey};
use sw_model::IdFp;
use sw_protocol::cbor;
use sw_protocol::ports::IdentityPort as _;
use zeroize::Zeroizing;

use super::ports::Drawn;
use sw_device::CitadelIdentity;

const BAD: &str = "what this app kept about its sign-in cannot be read";

pub struct Keys {
    sign_seed: Zeroizing<[u8; SIGN_SEED_LEN]>,
    kem_seed: Zeroizing<[u8; KEM_SEED_LEN]>,
    pub sign: SigningKey,
    pub kem: KemSecretKey,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys").finish_non_exhaustive()
    }
}

impl Keys {
    pub fn generate(drawn: &mut Drawn) -> Self {
        Self::from_seeds(Zeroizing::new(drawn.array()), Zeroizing::new(drawn.array()))
    }

    fn from_seeds(
        sign_seed: Zeroizing<[u8; SIGN_SEED_LEN]>,
        kem_seed: Zeroizing<[u8; KEM_SEED_LEN]>,
    ) -> Self {
        Self {
            sign: SigningKey::from_seed(&sign_seed),
            kem: KemSecretKey::from_seed(&kem_seed),
            sign_seed,
            kem_seed,
        }
    }
}

#[derive(Debug)]
pub struct Held {
    pub keys: Keys,
    pub issuer: Vec<u8>,
    pub assertion: Vec<u8>,
    /// When the assertion stops being good for enrolling.
    pub until_s: u64,
    pub me: IdFp,
    /// When this app signed in.
    pub since_ms: u64,
    /// This app's ENROL, once the node lists it: what proves its keys to every reader.
    pub proof: Option<Vec<u8>>,
}

impl Held {
    pub fn new(
        keys: Keys,
        issuer: Vec<u8>,
        assertion: Vec<u8>,
        since_ms: u64,
        proof: Option<Vec<u8>>,
    ) -> Result<Self, &'static str> {
        let key = MlDsa65Pk::from_bytes(&issuer).map_err(|_| BAD)?;
        // Judged when it was given: it is a ticket for enrolling, not a lease.
        let signed_in = open_assertion(&assertion, &key, since_ms / 1000).map_err(|_| BAD)?;
        let me = CitadelIdentity.id_fp(signed_in.identity.as_bytes());
        Ok(Self {
            keys,
            issuer,
            assertion,
            until_s: signed_in.exp_s,
            me: me.map_err(|_| BAD)?,
            since_ms,
            proof,
        })
    }

    pub fn to_bytes(&self) -> Result<Zeroizing<Vec<u8>>, String> {
        let proof = Value::Bytes(self.proof.clone().unwrap_or_default());
        let fields = [
            Value::Bytes(self.keys.sign_seed.to_vec()),
            Value::Bytes(self.keys.kem_seed.to_vec()),
            Value::Bytes(self.issuer.clone()),
            Value::Bytes(self.assertion.clone()),
            Value::from(self.since_ms),
            proof,
        ];
        let map = (1u8..).zip(fields).map(|(k, v)| (Value::from(k), v));
        cbor::encode(&Value::Map(map.collect()))
            .map(Zeroizing::new)
            .map_err(|e| format!("{e:?}"))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        let Ok(Value::Map(fields)) = cbor::decode(bytes) else {
            return Err(BAD);
        };
        let values: Vec<Value> = fields.into_iter().map(|(_, v)| v).collect();
        let [
            Value::Bytes(sign),
            Value::Bytes(kem),
            Value::Bytes(issuer),
            Value::Bytes(assertion),
            Value::Integer(since),
            proof,
        ] = <[Value; 6]>::try_from(values).map_err(|_| BAD)?
        else {
            return Err(BAD);
        };
        let (sign, kem) = (Zeroizing::new(sign), Zeroizing::new(kem));
        let keys = Keys::from_seeds(
            Zeroizing::new(sign.as_slice().try_into().map_err(|_| BAD)?),
            Zeroizing::new(kem.as_slice().try_into().map_err(|_| BAD)?),
        );
        let proof = match proof {
            Value::Bytes(p) => Some(p).filter(|p| !p.is_empty()),
            _ => return Err(BAD),
        };
        let since = u64::try_from(since).map_err(|_| BAD)?;
        Self::new(keys, issuer, assertion, since, proof)
    }
}
