//! What the synchronized.work app does first, with the agent people run and the node of this
//! branch: a member signed in to their workspace opens the app, the agent opens its session to
//! the node, and one message goes each way over it.

mod support;

use std::time::Duration;

use citadel_internal_service_types::{
    AppSessionState, IdentityDiscovery, IdentityOutcome, InternalServiceRequest as Request,
    InternalServiceResponse as Response, SessionStatus,
};
use sw_protocol::payload::{Link, LinkOp, Payload};
use sw_protocol::signed::SwMessage;
use uuid::Uuid;

use support::Failure;
use support::agent::{self, Page};
use support::node::{self, Node};
use support::workspace_server::{self, APP_ID, WorkspaceServer};

const INSTALL: &str = "0f3a9c2e-1d2e-4f00-9a00-000000000001";
const HANDLE: &str = "alice";
/// agent-v0.15.44 handles each request on its own, so a message sent right after the greeting can
/// overtake it, and the node takes none before it. The next agent release sends them in order:
/// this pause goes when Cargo.toml names it.
const UNTIL_THE_AGENT_KEEPS_THE_ORDER: Duration = Duration::from_secs(1);
const ANSWERED_WITHIN: Duration = Duration::from_secs(15);

/// The member gets an identity and signs in to their workspace with it; their session's CID.
async fn signed_in(page: &mut Page, workspace: &WorkspaceServer) -> Result<u64, Failure> {
    let request_id = Uuid::new_v4();
    page.send(Request::IdentityCreate {
        request_id,
        unlock_password: b"a long unlock passphrase".to_vec().into(),
    })
    .await?;
    page.expect("creating the identity", |r| match r {
        Response::IdentitySuccess(s) => {
            matches!(s.outcome, IdentityOutcome::Created { .. }).then_some(Ok(()))
        }
        Response::IdentityFailure(f) => Some(Err(f.message)),
        _ => None,
    })
    .await??;
    page.send(Request::RegisterIdentity {
        resume_lifetime_s: None,
        request_id,
        server_addr: workspace.address.clone(),
        handle: HANDLE.to_owned(),
        full_name: "Alice".to_owned(),
        discovery: IdentityDiscovery::Pinned {
            server_fp: workspace.fingerprint.clone(),
        },
        session_security_settings: citadel_sdk::prelude::default_session_security_settings(),
        server_password: None,
        admission_token: None,
    })
    .await?;
    let cid = page
        .expect("signing in to the workspace", |r| match r {
            Response::ConnectSuccess(s) => Some(Ok(s.cid)),
            Response::ConnectFailure(f) => Some(Err(f.message)),
            Response::RegisterFailure(f) => Some(Err(f.message)),
            _ => None,
        })
        .await??;
    Ok(cid)
}

async fn opened(
    page: &mut Page,
    cid: u64,
    workspace: &WorkspaceServer,
) -> Result<AppSessionState, Failure> {
    page.send(Request::AppSessionOpen {
        request_id: Uuid::new_v4(),
        cid,
        app_id: APP_ID.to_owned(),
        install_id: INSTALL.to_owned(),
        acting_username: format!("{HANDLE}@{}", workspace.address),
        server: node::DOMAIN.to_owned(),
    })
    .await?;
    let answer = page.expect("opening the app's session", |r| match r {
        Response::AppSessionState(s) => Some(Ok(s)),
        Response::AppSessionFailure(f) => Some(Err(format!("{f:?}"))),
        _ => None,
    });
    Ok(answer
        .await?
        .map_err(|f| format!("the released agent could not open a session to this node: {f}"))?)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_released_agent_opens_the_apps_session_and_a_message_goes_each_way()
-> Result<(), Failure> {
    let node = Node::start(citadel_internal_service_test_common::get_free_port())?;
    let workspace = workspace_server::start()?;
    let store = tempfile::tempdir()?;
    let mut page = agent::start(&node, store.path()).await?;
    let cid = signed_in(&mut page, &workspace).await?;

    let session = opened(&mut page, cid, &workspace).await?;
    assert_eq!(session.state, SessionStatus::Connected);

    // The app greets the node and redeems a link code. Nobody minted this one, so the node
    // answers with a receipt that names that very message and refuses it.
    let hello = SwMessage::Unsigned(sw_client::live::hello("agent-session")).to_bytes()?;
    let redeem = SwMessage::Unsigned(Payload::Link(Link {
        op: LinkOp::Redeem,
        code: "AAAAAAAA".to_owned(),
        acting_username: Some(HANDLE.to_owned()),
        install_id: Some(INSTALL.to_owned()),
        node_id: Some("node-1".to_owned()),
    }))
    .to_bytes()?;
    let send = |body: Vec<u8>| Request::AppSessionSend {
        request_id: Uuid::new_v4(),
        cid,
        install_id: INSTALL.to_owned(),
        session: session.session,
        body,
    };
    page.send(send(hello)).await?;
    tokio::time::sleep(UNTIL_THE_AGENT_KEEPS_THE_ORDER).await;
    page.send(send(redeem.clone())).await?;
    let answer = page.expect("the node's answer", |r| match r {
        Response::AppSessionMessage(m) if m.session == session.session => Some(Ok(m.body)),
        Response::AppSessionFailure(f) => Some(Err(format!("{f:?}"))),
        _ => None,
    });
    let body = tokio::time::timeout(ANSWERED_WITHIN, answer)
        .await
        .map_err(|_| "the node did not answer the app's message")???;
    let SwMessage::Unsigned(Payload::PadReceipt(receipt)) = SwMessage::from_bytes(&body)? else {
        return Err("the node answered something other than a receipt".into());
    };
    assert_eq!(receipt.id, sw_crypto::sha3_256(&redeem));
    assert!(!receipt.stored);
    Ok(())
}
