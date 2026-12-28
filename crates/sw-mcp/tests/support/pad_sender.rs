//! A scratchpad sender outside any daemon: Alice's Device, her ENROL-by-assertion proof and
//! notes she signs, for tests that hand relayed bytes straight to a Device.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use citadel_identity::{MlDsa65Pk, SignInAssertion};
use data_encoding::BASE64URL_NOPAD;
use sw_crypto::{KemSecretKey, SigningKey, kid_of};
use sw_mcp::daemon::now_ms;
use sw_model::{EndpointKind, IdFp};
use sw_protocol::body::{Audience, Body};
use sw_protocol::gate::SignedInFor;
use sw_protocol::pad::{Place, Recipient, seal_text};
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;

use super::pad_world::person;

pub const SENDER_CID: u64 = 5555;

/// A Device of the Person `person_seed`, outside any daemon.
pub struct Alice {
    pub id: IdFp,
    pub cid: u64,
    pub sign: SigningKey,
    pub kem: KemSecretKey,
    pub proof: Vec<u8>,
}

pub fn alice(issuer_key: &citadel_identity::ServerKey) -> Alice {
    device(issuer_key, 0xA1, 0x61, SENDER_CID)
}

pub fn device(
    issuer_key: &citadel_identity::ServerKey,
    person_seed: u8,
    key_seed: u8,
    cid: u64,
) -> Alice {
    device_for(
        issuer_key,
        (SignedInFor::Machine, "laptop"),
        person_seed,
        key_seed,
        cid,
    )
}

/// The same, called `name` and signed in for `what`.
pub fn device_for(
    issuer_key: &citadel_identity::ServerKey,
    (what, name): (SignedInFor, &str),
    person_seed: u8,
    key_seed: u8,
    cid: u64,
) -> Alice {
    let (identity, id) = person(person_seed);
    let sign = SigningKey::from_seed(&[key_seed; 32]);
    let kem = KemSecretKey::from_seed(&[key_seed; 64]);
    let assertion = SignInAssertion {
        identity: MlDsa65Pk::from_bytes(identity.public_key().as_bytes()).unwrap(),
        device: format!(
            "{name}#{}",
            BASE64URL_NOPAD.encode(&kid_of(sign.public_key()))
        ),
        aud: what.audience().into(),
        exp_s: now_ms() / 1000 + 3600,
        nonce: [9; 32],
    };
    let enrol = Payload::Enrol(Enrol {
        op: EnrolOp::Enrol,
        epoch: 1,
        endpoint_cid: Some(cid),
        kind: Some(EndpointKind::Device),
        pubkeys: Some(PubKeys {
            sign: Bytes(sign.public_key().to_vec()),
            seal: Some(Bytes(kem.encapsulation_key().to_vec())),
        }),
        kid: None,
        assertion: Some(Bytes(issuer_key.sign_assertion(&assertion).unwrap())),
    });
    let mut out = Alice {
        id,
        cid,
        sign,
        kem,
        proof: Vec::new(),
    };
    out.proof = out.signed(enrol, 0);
    out
}

impl Alice {
    pub fn kid(&self) -> [u8; 32] {
        kid_of(self.sign.public_key())
    }

    pub fn signed(&self, payload: Payload, nonce: u8) -> Vec<u8> {
        let now = now_ms();
        let body = Body {
            iss: self.id.clone(),
            from: self.cid,
            aud: Audience::Node,
            iat: now,
            exp: now + payload.max_lifetime_ms(),
            nonce: [nonce; 16],
            seq: now + u64::from(nonce),
            payload,
        };
        SwMessage::signed(&body, &self.sign)
            .unwrap()
            .to_bytes()
            .unwrap()
    }
}

pub fn note(a: &Alice, to: &IdFp, cid: u64, ek: &[u8], nonce: u8) -> Vec<u8> {
    note_in("p", a, Some(to), cid, ek, nonce)
}

/// A note whose text does not say whose it is.
pub fn note_in(
    project: &str,
    a: &Alice,
    to: Option<&IdFp>,
    cid: u64,
    ek: &[u8],
    nonce: u8,
) -> Vec<u8> {
    let text = PadText {
        body: "free to merge".into(),
        refs: vec![],
    };
    note_of(project, a, to, (cid, ek), nonce, &text)
}

/// To everybody, as this release writes it.
pub fn bound_note(project: &str, a: &Alice, cid: u64, ek: &[u8], nonce: u8) -> Vec<u8> {
    let text = PadText {
        body: "free to merge".into(),
        refs: vec!["PR 1".into()],
    };
    let place = Place {
        project,
        writer: &a.kid(),
        about: None,
    };
    let text = text.bound(place).unwrap();
    note_of(project, a, None, (cid, ek), nonce, &text)
}

/// A note in one's own space from and for the agents `named`; its bytes and id.
pub fn own_note(
    space: &str,
    a: &Alice,
    to: (u64, &[u8]),
    nonce: u8,
    named: &sw_protocol::agent::Named,
) -> (Vec<u8>, String) {
    let text = PadText {
        body: "look at PR 9".into(),
        refs: vec![],
    };
    let place = Place {
        project: space,
        writer: &a.kid(),
        about: None,
    };
    let text = text.naming(named).bound(place).unwrap();
    let note = note_of(space, a, None, to, nonce, &text);
    let id = data_encoding::HEXLOWER.encode(&super::says::id_of(&note));
    (note, id)
}

fn note_of(
    project: &str,
    a: &Alice,
    to: Option<&IdFp>,
    (cid, ek): (u64, &[u8]),
    nonce: u8,
    text: &PadText,
) -> Vec<u8> {
    let body = seal_text(
        text,
        &[Recipient { cid, seal_pk: ek }],
        &mut LabelledEntropy::new("g"),
    )
    .unwrap();
    let n = PadNote {
        project: project.into(),
        scope: if to.is_some() {
            PadScope::Members
        } else {
            PadScope::All
        },
        to: to.cloned().into_iter().collect(),
        body,
        proof: Bytes(a.proof.clone()),
    };
    a.signed(Payload::PadNote(n), nonce)
}
