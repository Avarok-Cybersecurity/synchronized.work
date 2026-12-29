//! The sign-in server, played with the testkit's key, by its rule for a version 2 completion
//! (`sign-in-with-citadel.md` §1b): the challenge the person approved is the one made from the
//! verifier and the device that came, or there is no assertion.

use super::*;

pub(super) fn issuer_key() -> ServerKey {
    ServerKey::from_seed(&sw_testkit::pad::ISSUER_SEED)
}

pub fn config() -> SignInConfig {
    SignInConfig {
        issuer: ISSUER.into(),
        issuer_key: issuer_key().public_key().clone(),
        through: "synchronized.work".into(),
        return_url: "https://work.avarok.net/sign-in/code".into(),
        device_name: "citadel-app".into(),
    }
}

impl TalkWorld {
    /// The challenge of the address on the card, which Alice approved.
    fn approved(&self) -> String {
        let url = &self.card().copy.as_ref().unwrap().text;
        let from = url.split("&challenge=").nth(1).unwrap();
        from.split('&').next().unwrap().to_owned()
    }

    /// `/sign-in/complete`, through the host between.
    pub(super) fn complete(&mut self, json: &[u8]) -> (u16, Vec<u8>) {
        if let Some((status, reason)) = self.refuse_code {
            return (status, format!(r#"{{"error":"{reason}"}}"#).into_bytes());
        }
        let mut r: serde_json::Value = serde_json::from_slice(json).unwrap();
        if let Some(change) = self.on_the_way {
            change(&mut r);
        }
        let (status, body) = self.decide(&r);
        if status == 200 {
            self.answered.clone_from(&body);
        }
        match &self.instead {
            Some(other) => (200, other.clone()),
            None => (status, body),
        }
    }

    fn decide(&self, r: &serde_json::Value) -> (u16, Vec<u8>) {
        let field = |k: &str| r[k].as_str().unwrap().to_owned();
        assert_eq!(
            (field("client"), field("code")),
            ("synchronized.work".into(), CODE.into())
        );
        let verifier = BASE64URL_NOPAD
            .decode(field("verifier").as_bytes())
            .unwrap();
        let device = field("device");
        let input = match r["v"].as_u64() {
            Some(1) => verifier,
            Some(2) => {
                let len = u16::try_from(device.len()).unwrap().to_be_bytes();
                let tag = b"citadel-sign-in-challenge-v2\0";
                [tag, verifier.as_slice(), &len, device.as_bytes()].concat()
            }
            _ => return (400, br#"{"error":"malformed_request"}"#.to_vec()),
        };
        let nonce = sw_crypto::sha3_256(&input);
        if BASE64URL_NOPAD.encode(&nonce) != self.approved() {
            return (400, br#"{"error":"verifier_mismatch"}"#.to_vec());
        }
        let a = SignInAssertion {
            identity: MlDsa65Pk::from_bytes(self.pad.a.identity.public_key()).unwrap(),
            device,
            aud: SignedInFor::App.audience().into(),
            exp_s: NOW / 1000 + 3600,
            nonce,
        };
        let assertion = BASE64URL_NOPAD.encode(&self.issuer.sign_assertion(&a).unwrap());
        let body = serde_json::json!({ "v": 1, "issuer": ISSUER, "assertion": assertion });
        (200, serde_json::to_vec(&body).unwrap())
    }
}
