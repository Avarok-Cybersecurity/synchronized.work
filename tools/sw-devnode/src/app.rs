//! `sw-devnode app`: what the member's Citadel agent and the sign-in server are to the Citadel
//! App, for a browser test that has neither. One JSON object a line.
//!
//! - in  `{"send":"<b64url>"}`: an `SwMessage` for the node
//! - in  `{"fetch":{"id":1,"path":"/sign-in/complete","body":"<b64url>"}}`: a request to the
//!   sign-in server, answered `{"fetched":{"id":1,"status":200,"body":"<b64url>"}}`
//! - out `{"state":"connected","cid":"…"}`, `connecting` or `closed`
//! - out `{"message":"<b64url>"}`: an `SwMessage` from the node
//!
//! The account is a Citadel one of its own on the node, as an agent registers it. The sign-in
//! server is the KAT issuer, and [`CODE`] is always the code its page would have shown.

use std::io::BufRead;
use std::time::Duration;

use citadel_identity::{Identity, MlDsa65Pk, SignInAssertion, WellKnownCitadel, canonical_domain};
use citadel_sdk::prelude::{BackendType, CertVerification, WebSocketEndpoint};
use data_encoding::BASE64URL_NOPAD as B64;
use serde_json::{Value, json};
use sw_client::{SessionPort as _, SessionState};
use sw_mcp::adapters::CitadelIdentity;
use sw_mcp::daemon::now_ms;
use sw_mcp::session::{CitadelSession, SessionSettings};
use sw_protocol::ports::IdentityPort as _;

const CODE: &str = "K7QM-2XRA";
const ISSUER: &str = "work.avarok.net";

fn said(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn reply(id: &Value, (status, body): (u16, Vec<u8>)) {
    println!(
        "{}",
        json!({ "fetched": { "id": id, "status": status, "body": B64.encode(&body) } })
    );
}

/// The sign-in server's two answers the App asks for.
fn issuer(identity: &Identity, fetch: &Value) -> Result<(u16, Vec<u8>), String> {
    let key = super::kat_issuer()?;
    if fetch["path"] == "/.well-known/citadel" {
        let doc = WellKnownCitadel {
            v: 1,
            canonical_domain: canonical_domain(ISSUER).map_err(said)?,
            citadel_wss: None,
            server_key: key.public_key().clone(),
            former_domains: vec![],
            issued_at_s: now_ms() / 1000,
        };
        return Ok((200, key.sign_well_known(&doc).map_err(said)?));
    }
    let body = fetch["body"].as_str().ok_or("a fetch has a body")?;
    let body = B64.decode(body.as_bytes()).map_err(said)?;
    let r: Value = serde_json::from_slice(&body).map_err(said)?;
    let refuse = |why: &str| Ok((400, json!({ "error": why }).to_string().into_bytes()));
    if r["code"] != CODE {
        return refuse("unknown_code");
    }
    let (Some(device), Some(verifier)) = (r["device"].as_str(), r["verifier"].as_str()) else {
        return refuse("malformed_request");
    };
    let verifier = B64.decode(verifier.as_bytes()).map_err(said)?;
    let assertion = SignInAssertion {
        identity: MlDsa65Pk::from_bytes(identity.public_key().as_bytes()).map_err(said)?,
        device: device.to_owned(),
        aud: "synchronized.work".into(),
        exp_s: now_ms() / 1000 + 86_400,
        nonce: sw_crypto::sha3_256(&verifier),
    };
    let signed = key.sign_assertion(&assertion).map_err(said)?;
    let answer = json!({ "v": 1, "issuer": ISSUER, "assertion": B64.encode(&signed) });
    Ok((200, answer.to_string().into_bytes()))
}

fn state_line(state: &SessionState) -> Value {
    match state {
        SessionState::Connected { cid } => {
            json!({ "state": "connected", "cid": cid.to_string() })
        }
        SessionState::Connecting => json!({ "state": "connecting" }),
        SessionState::Disconnected { reason } => json!({ "state": "closed", "reason": reason }),
    }
}

pub fn run(port: u16, seed: &str) -> Result<String, String> {
    let identity = Identity::from_seed(&super::seed32(seed)?);
    let id = CitadelIdentity.id_fp(identity.public_key().as_bytes());
    let url = format!("ws://127.0.0.1:{port}/citadel");
    let settings = SessionSettings {
        endpoint: WebSocketEndpoint::parse(&url).map_err(|e| e.to_string())?,
        username: format!("{}.app@synchronized.work", id.map_err(said)?),
        password: String::from("a published test password").into(),
        backend: BackendType::InMemory,
        reconnect_delay: Duration::from_secs(1),
        stun_servers: super::serve::LOOPBACK_STUN
            .split(',')
            .map(str::to_owned)
            .collect(),
        cert_verification: CertVerification::SelfSignedAccepted,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let (mut session, _node) = CitadelSession::start(settings)?;
        let watch = session.watcher();
        let (lines_tx, mut lines) = tokio::sync::mpsc::unbounded_channel::<String>();
        std::thread::spawn(move || {
            let read = std::io::stdin().lock().lines().map_while(Result::ok);
            for line in read {
                if lines_tx.send(line).is_err() {
                    return;
                }
            }
        });
        loop {
            tokio::select! {
                () = watch.changed() => println!("{}", state_line(&session.state())),
                m = session.recv() => match m {
                    Some(m) => println!("{}", json!({ "message": B64.encode(&m) })),
                    None => return Err("the Citadel node has stopped".into()),
                },
                line = lines.recv() => {
                    let Some(line) = line else { return Ok("closed".into()) };
                    let asked: Value = serde_json::from_str(&line).map_err(said)?;
                    if let Some(m) = asked["send"].as_str() {
                        let m = B64.decode(m.as_bytes()).map_err(said)?;
                        session.send(m).map_err(said)?;
                    } else {
                        let fetch = &asked["fetch"];
                        reply(&fetch["id"], issuer(&identity, fetch)?);
                    }
                }
            }
        }
    })
}
