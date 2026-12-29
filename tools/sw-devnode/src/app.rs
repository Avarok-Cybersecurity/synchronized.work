//! `sw-devnode app`: what the member's Citadel agent is to the Citadel App, for a browser test
//! that has none. One JSON object a line.
//!
//! - in  `{"send":"<b64url>"}`: an `SwMessage` for the node
//! - in  `{"fetch":{"id":1,"method":"POST","url":"https://…","body":"<b64url>"}}`: a request over
//!   `net.host`, answered `{"fetched":{"id":1,"status":200,"body":"<b64url>"}}`, or
//!   `{"fetched":{"id":1}}` when the agent's policy refuses it ([`crate::fetch`])
//! - out `{"state":"connected","cid":"…"}`, `connecting` or `closed`
//! - out `{"message":"<b64url>"}`: an `SwMessage` from the node
//!
//! The account is a Citadel one of its own on the node, as an agent registers it.

use std::io::BufRead;
use std::time::Duration;

use citadel_identity::Identity;
use citadel_sdk::prelude::{BackendType, CertVerification, WebSocketEndpoint};
use data_encoding::BASE64URL_NOPAD as B64;
use serde_json::{Value, json};
use sw_client::{SessionPort as _, SessionState};
use sw_mcp::adapters::CitadelIdentity;
use sw_mcp::session::{CitadelSession, SessionSettings};
use sw_protocol::ports::IdentityPort as _;

use crate::fetch::{Fetched, fetch};

fn said(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn reply(id: &Value, answer: Fetched) {
    let fetched = match answer {
        Some((status, body)) => json!({ "id": id, "status": status, "body": B64.encode(&body) }),
        None => json!({ "id": id }),
    };
    println!("{}", json!({ "fetched": fetched }));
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

pub fn run(port: u16, seed: &str, hosts: &str) -> Result<String, String> {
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
                        let asked = &asked["fetch"];
                        reply(&asked["id"], fetch(&identity, hosts, asked)?);
                    }
                }
            }
        }
    })
}
