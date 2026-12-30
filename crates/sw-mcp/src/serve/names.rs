//! What this session's agent goes by here: `serve --as`, or what its client calls itself over
//! MCP. The daemon numbers a second one of the same name, so the name is the daemon's answer.

use std::sync::Arc;
use std::time::Duration;

use rmcp::RoleServer;
use rmcp::service::Peer;
use serde_json::Value;
use sw_protocol::agent::AgentName;
use tokio::sync::{Mutex, SetOnce};

use crate::ipc::{Endpoint, NOT_A_REQUEST, Request, call_async};

/// The daemon keeps a name for three times as long.
const RENEW: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub(super) struct Name {
    socket: Endpoint,
    agent_id: String,
    wanted: Arc<SetOnce<AgentName>>,
    /// What the daemon last answered, asked for again after it restarted.
    had: Arc<Mutex<Option<String>>>,
}

impl Name {
    pub(super) fn new(socket: Endpoint, agent_id: String, given: Option<AgentName>) -> Self {
        Self {
            socket,
            agent_id,
            wanted: Arc::new(given.map_or_else(SetOnce::new, |n| SetOnce::new_with(Some(n)))),
            had: Arc::default(),
        }
    }

    /// Takes the client's own name unless the session was given one.
    pub(super) fn take_from(&self, peer: &Peer<RoleServer>) {
        if self.wanted.initialized() {
            return;
        }
        let client = peer.peer_info().map(|i| i.client_info.name.clone());
        let name = AgentName::from_client(client.as_deref().unwrap_or_default());
        if self.wanted.set(name).is_err() {
            eprintln!("sw-mcp serve: this session already has a name");
        }
    }

    /// The name it holds now; `None` at a daemon from before names.
    pub(super) async fn held(&self) -> Result<Option<String>, String> {
        let wanted = self.wanted.wait().await;
        let mut had = self.had.lock().await;
        let request = Request::AgentHere {
            agent_id: self.agent_id.clone(),
            name: wanted.to_string(),
            had: had.clone(),
        };
        match call_async(self.socket.clone(), request, 0).await {
            Ok(v) => {
                let name = v.get("name").and_then(Value::as_str);
                *had = Some(name.ok_or("the daemon gave no name")?.to_owned());
                Ok(had.clone())
            }
            Err(e) if e.starts_with(NOT_A_REQUEST) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `request` asked by this agent, and the name it goes by.
    pub(super) async fn asking(
        &self,
        request: Request,
    ) -> Result<(Request, Option<String>), String> {
        let name = self.held().await?;
        let request = match &name {
            Some(n) => Request::As {
                name: n.clone(),
                request: Box::new(request),
            },
            None => request,
        };
        Ok((request, name))
    }

    /// Keeps the name while the session runs.
    pub(super) async fn hold(self) {
        loop {
            if let Err(e) = self.held().await {
                eprintln!("sw-mcp serve: keeping this session's name: {e}");
            }
            tokio::time::sleep(RENEW).await;
        }
    }

    /// Tells the daemon that this session's agent does something now, in `cwd`.
    pub(super) async fn acted(&self, cwd: &str) -> Result<(), String> {
        let acted = Request::Acted {
            cwd: cwd.to_owned(),
        };
        let (acted, _) = self.asking(acted).await?;
        match call_async(self.socket.clone(), acted, 0).await {
            Err(e) if !e.starts_with(NOT_A_REQUEST) => Err(e),
            _ => Ok(()),
        }
    }

    pub(super) async fn leave(&self) -> Result<(), String> {
        let gone = Request::AgentGone {
            agent_id: self.agent_id.clone(),
        };
        match call_async(self.socket.clone(), gone, 0).await {
            Err(e) if !e.starts_with(NOT_A_REQUEST) => Err(e),
            _ => Ok(()),
        }
    }
}
