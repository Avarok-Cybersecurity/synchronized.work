//! The sign-in server, played with the testkit's key: who it is, and what a code is worth.

use super::*;

impl TalkWorld {
    pub(super) fn well_known(&self) -> Vec<u8> {
        let doc = WellKnownCitadel {
            v: 1,
            canonical_domain: canonical_domain(ISSUER).unwrap(),
            citadel_wss: None,
            server_key: self.issuer.public_key().clone(),
            former_domains: vec![],
            issued_at_s: NOW / 1000,
        };
        self.issuer.sign_well_known(&doc).unwrap()
    }

    /// `/sign-in/complete`, for Alice, who approved the app's address.
    pub(super) fn complete(&self, json: &[u8]) -> (u16, Vec<u8>) {
        if let Some((status, reason)) = self.refuse_code {
            return (status, format!(r#"{{"error":"{reason}"}}"#).into_bytes());
        }
        let r: serde_json::Value = serde_json::from_slice(json).unwrap();
        let field = |k: &str| r[k].as_str().unwrap().to_owned();
        assert_eq!(
            (field("client"), field("code")),
            ("synchronized.work".into(), CODE.into())
        );
        let verifier = BASE64URL_NOPAD
            .decode(field("verifier").as_bytes())
            .unwrap();
        let a = SignInAssertion {
            identity: MlDsa65Pk::from_bytes(self.pad.a.identity.public_key()).unwrap(),
            device: field("device"),
            aud: SignedInFor::App.audience().into(),
            exp_s: NOW / 1000 + 3600,
            nonce: sw_crypto::sha3_256(&verifier),
        };
        let assertion = BASE64URL_NOPAD.encode(&self.issuer.sign_assertion(&a).unwrap());
        let body = serde_json::json!({ "v": 1, "issuer": ISSUER, "assertion": assertion });
        (200, serde_json::to_vec(&body).unwrap())
    }
}
