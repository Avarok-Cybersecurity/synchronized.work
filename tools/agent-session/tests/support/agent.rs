//! The member's agent: the library the released binary is built from, driven through the requests
//! the Citadel page makes. Only what names the outside world is this test's: the node is pinned
//! at its loopback port (the binary looks it up at the node's domain), and keys stay in memory.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use citadel_identity::NONCE_LEN;
use citadel_internal_service::kernel::CitadelWorkspaceService;
use citadel_internal_service::kernel::identity::{
    IdentityConfig, MemoryIdentityStore, MonotonicClock, ServerIdentityAnswer, ServerIdentityCodec,
    SignLimits, WellKnownFetch,
};
use citadel_internal_service::{AppNetConfig, AppSessionConfig, PinEntry};
use citadel_internal_service_connector::connector::{
    InternalServiceConnector, WrappedSink, WrappedStream,
};
use citadel_internal_service_connector::io_interface::tcp::TcpIOInterface;
use citadel_internal_service_test_common as common;
use citadel_internal_service_test_common::node_settings::TestNode;
use citadel_internal_service_types::{InternalServiceRequest, InternalServiceResponse};
use citadel_sdk::prelude::*;
use futures::StreamExt;
use serde_json::Value;

use super::workspace_server::{Grants, challenge};
use super::{Failure, node};

const ANSWER_WITHIN: Duration = Duration::from_secs(60);

struct Codec;

impl ServerIdentityCodec for Codec {
    fn challenge(&self, nonce: &[u8; NONCE_LEN]) -> Result<Vec<u8>, String> {
        Ok(challenge(nonce))
    }

    fn answer(&self, frame: &[u8]) -> Option<ServerIdentityAnswer> {
        let said: Value = serde_json::from_slice(frame).ok()?;
        let answer = &said["Response"]["ServerIdentity"];
        Some(ServerIdentityAnswer {
            domain: answer["domain"].as_str()?.to_owned(),
            pk: serde_json::from_value(answer["pk"].clone()).ok()?,
            sig: serde_json::from_value(answer["sig"].clone()).ok()?,
        })
    }
}

/// The node is pinned and the workspace server is named by its address: nothing is looked up.
struct NoLookup;

#[async_trait::async_trait]
impl WellKnownFetch for NoLookup {
    async fn fetch(&self, domain: &citadel_identity::CanonicalDomain) -> Result<Vec<u8>, String> {
        Err(format!("{domain} was to be dialled where it is pinned"))
    }
}

/// The page's end of the agent's socket.
pub struct Page {
    sink: WrappedSink<TcpIOInterface>,
    stream: WrappedStream<TcpIOInterface>,
}

impl Page {
    pub async fn send(&mut self, request: InternalServiceRequest) -> Result<(), Failure> {
        common::send(&mut self.sink, request).await
    }

    /// The first response `pick` accepts; notifications that are not it are passed over.
    pub async fn expect<T>(
        &mut self,
        what: &str,
        pick: impl Fn(InternalServiceResponse) -> Option<T>,
    ) -> Result<T, Failure> {
        let answered = async {
            while let Some(response) = self.stream.next().await {
                if let Some(found) = pick(response) {
                    return Ok(found);
                }
            }
            Err(format!("{what}: the agent closed the connection").into())
        };
        tokio::time::timeout(ANSWER_WITHIN, answered)
            .await
            .map_err(|_| format!("{what}: no answer within {ANSWER_WITHIN:?}"))?
    }
}

/// Starts the agent with its accounts under `store` and opens the page's connection to it.
pub async fn start(node: &node::Node, store: &Path) -> Result<Page, Failure> {
    let bind: SocketAddr = format!("127.0.0.1:{}", common::get_free_port()).parse()?;
    let kernel = CitadelWorkspaceService::<_, StackedRatchet>::new_tcp(
        bind,
        citadel_internal_service::SERVER_RECONNECT,
        common::test_transfers(),
        common::test_launcher(),
        common::TEST_SERVER_CERTIFICATE,
        common::test_tenant_hosts(),
    )
    .await?
    .with_identity(IdentityConfig {
        store: Arc::new(MemoryIdentityStore::default()),
        well_known: Arc::new(NoLookup),
        codec: Arc::new(Codec),
        unlock_idle: Duration::from_secs(3600),
        sign_limits: SignLimits::PROTOCOL,
        clock: Arc::new(MonotonicClock),
    })
    .with_app_net(
        AppNetConfig {
            page_origin_hosts: vec!["app.test.invalid".to_owned()],
            agent_port: bind.port(),
        },
        Arc::new(Grants),
    )
    .with_app_sessions(AppSessionConfig::new([PinEntry {
        domain: node::DOMAIN.to_owned(),
        fingerprint: node::Node::fingerprint(),
        dial: format!("127.0.0.1:{}", node.tcp_port),
    }])?);
    let mut builder = NodeBuilder::<StackedRatchet>::default();
    let agent = common::test_stun_servers()
        .apply(&mut builder)
        .with_direct_path(PRODUCTION_DIRECT_PATH_POLICY)
        .with_backend(BackendType::Filesystem(store.display().to_string()))
        .with_node_type(NodeType::Peer)
        .as_test_agent(&kernel)
        .build(kernel)?;
    tokio::spawn(async move {
        let ended = agent.await.map(|_| ());
        eprintln!("the agent ended: {ended:?}");
    });
    let until = tokio::time::Instant::now() + ANSWER_WITHIN;
    loop {
        match InternalServiceConnector::connect(bind).await {
            Ok(connection) => {
                let (sink, stream) = connection.split();
                return Ok(Page { sink, stream });
            }
            Err(e) if tokio::time::Instant::now() > until => return Err(e),
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}
