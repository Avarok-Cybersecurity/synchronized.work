//! One session from its start to its end: its name, its wake-ups and its announced work are held
//! while it runs and given back when it is over.

use std::path::PathBuf;

use rmcp::ServiceExt as _;
use sw_protocol::agent::AgentName;

use super::{SwServer, channel, work_tools};
use crate::config::Config;
use crate::home::Home;
use crate::ipc::{Request, call_async};

pub async fn run(
    home: Home,
    config: Config,
    push: bool,
    name: Option<AgentName>,
) -> Result<(), String> {
    let cwd: PathBuf = std::env::current_dir().map_err(|e| e.to_string())?;
    let socket = home.ipc().clone();
    let server = SwServer::new(home, config, cwd.to_string_lossy().into_owned(), push, name);
    let (agent, announced) = (server.agent_id.clone(), server.announced.clone());
    let name = server.name.clone();
    let service = server
        .serve(rmcp::transport::io::stdio())
        .await
        .map_err(|e| e.to_string())?;
    name.take_from(service.peer());
    tokio::spawn(name.clone().hold());
    if push {
        let peer = service.peer().clone();
        tokio::spawn(channel::push_loop(
            peer,
            socket.clone(),
            agent.clone(),
            name.clone(),
        ));
    }
    tokio::spawn(work_tools::renew_loop(socket.clone(), announced));
    let ended = service.waiting().await.map_err(|e| e.to_string());
    if let Err(e) = name.leave().await {
        eprintln!("sw-mcp serve: giving this session's name back: {e}");
    }
    // The session is over, so its work is released now rather than when the lease ends. The
    // daemon may be stopped; then there is nothing to release.
    if let Err(e) = call_async(socket, Request::WorkRelease { agent }, 0).await {
        eprintln!("sw-mcp serve: releasing this session's work: {e}");
    }
    ended.map(|_| ())
}
