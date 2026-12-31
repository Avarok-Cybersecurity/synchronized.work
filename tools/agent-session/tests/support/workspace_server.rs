//! The member's workspace server, which the agent asks whether the install may reach the node: a
//! real Citadel server on the agent's SDK that answers the two questions the agent has for it.
//! The grant question and its answer are this test's own JSON; the shipped codec is the workspace
//! protocol's, and which server an install may reach is not what is tested here.

use citadel_identity::{ServerKey, canonical_domain, fingerprint, server_id};
use citadel_internal_service::{AuthoritySignal, HostNetAuthority, KernelGrant, SessionLimits};
use citadel_internal_service_test_common as common;
use citadel_sdk::prefabs::server::client_connect_listener::ClientConnectListenerKernel;
use citadel_sdk::prelude::*;
use futures::StreamExt;
use serde_json::{Value, json};

use super::{Failure, node};

pub const APP_ID: &str = "work.synchronized.app";
const SEED: [u8; 32] = [0x32; 32];

pub struct WorkspaceServer {
    pub address: String,
    pub fingerprint: String,
}

/// The challenge every Citadel server answers, and the server's answer.
pub fn challenge(nonce: &[u8; 32]) -> Vec<u8> {
    json!({"Request": {"ServerIdentityChallenge": {"nonce": nonce}}})
        .to_string()
        .into_bytes()
}

fn answer(frame: &[u8], cid: u64, name: &str) -> Option<Vec<u8>> {
    let asked: Value = serde_json::from_slice(frame).ok()?;
    if let Some(question) = asked["q"].as_array() {
        let reply = json!({"grant": {"install_id": question[0], "tag": question[1]}});
        return Some(reply.to_string().into_bytes());
    }
    let nonce = asked["Request"]["ServerIdentityChallenge"]["nonce"].clone();
    let nonce: [u8; 32] = serde_json::from_value(nonce).ok()?;
    let key = ServerKey::from_seed(&SEED);
    let domain = canonical_domain(name).ok()?;
    let reply = json!({"Response": {"ServerIdentity": {
        "domain": domain.as_str(),
        "pk": key.public_key().as_bytes().to_vec(),
        "sig": key.sign_challenge(&domain, cid, &nonce),
    }}});
    Some(reply.to_string().into_bytes())
}

pub fn start() -> Result<WorkspaceServer, Failure> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = format!("127.0.0.1:{}", listener.local_addr()?.port());
    let name = address.clone();
    let kernel = ClientConnectListenerKernel::new(
        move |conn: CitadelClientServerConnection<StackedRatchet>| {
            let name = name.clone();
            async move {
                let cid = conn.cid;
                let (mut sink, mut stream) = conn.split();
                while let Some(frame) = stream.next().await {
                    if let Some(reply) = answer(frame.as_ref(), cid, &name) {
                        sink.send(reply).await?;
                    }
                }
                Ok(())
            }
        },
    );
    let (server, _) = common::server_test_node_on_listener(
        Box::new(kernel) as Box<dyn NetKernel<StackedRatchet>>,
        listener,
        |builder| {
            let id = server_id(ServerKey::from_seed(&SEED).public_key());
            builder
                .with_server_misc_settings(common::pq::pq_server_misc())
                .with_server_id(ServerId::new(id));
        },
    );
    tokio::spawn(async move {
        let ended = server.await.map(|_| ());
        eprintln!("the workspace server ended: {ended:?}");
    });
    Ok(WorkspaceServer {
        address,
        fingerprint: fingerprint(ServerKey::from_seed(&SEED).public_key()),
    })
}

/// The agent's side of the grant question: the install may hold a session to the node.
pub struct Grants;

impl HostNetAuthority for Grants {
    fn grant_query(&self, install_id: &str, tag: u64) -> Result<Vec<u8>, String> {
        Ok(json!({"q": [install_id, tag]}).to_string().into_bytes())
    }

    fn classify(&self, frame: &[u8]) -> AuthoritySignal {
        let said: Value = serde_json::from_slice(frame).unwrap_or(Value::Null);
        let grant = &said["grant"];
        let (Some(install_id), Some(tag)) = (grant["install_id"].as_str(), grant["tag"].as_u64())
        else {
            return AuthoritySignal::Unrelated;
        };
        AuthoritySignal::Grant {
            install_id: install_id.to_owned(),
            tag,
            grant: Some(KernelGrant {
                app_id: APP_ID.to_owned(),
                hosts: Vec::new(),
                private: false,
                servers: vec![node::DOMAIN.to_owned()],
                session: Some(SessionLimits {
                    max_msg_bytes: 65_536,
                    max_msgs_per_s: 8,
                }),
            }),
        }
    }
}
