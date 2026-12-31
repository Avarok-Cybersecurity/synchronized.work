//! The daemon's local endpoint (design §9: owner-only, never TCP), over [`transport`]: a Unix
//! socket (0600) or, on Windows, a named pipe only this user can open. One JSON request line,
//! one JSON answer line, per connection. `serve`, `hook`, `gate`, `trust` and `revoke` are
//! clients.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

mod hand;
mod request;
pub mod transport;
#[cfg(unix)]
mod unix;
mod wake;
#[cfg(windows)]
mod windows;

pub use hand::{HandRequest, OfferIn, SayIn};
pub use request::{BlockerIn, Request, WorkIn};
pub use transport::{Listener, Transport};
pub use wake::WakeRequest;

/// This platform's endpoint.
#[cfg(unix)]
pub type Endpoint = unix::UnixSocket;
/// This platform's endpoint.
#[cfg(windows)]
pub type Endpoint = windows::NamedPipe;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Ok(Value),
    Error(String),
}

impl Reply {
    pub fn into_result(self) -> Result<Value, String> {
        match self {
            Self::Ok(v) => Ok(v),
            Self::Error(e) => Err(e),
        }
    }
}

/// Seconds a client waits for an answer beyond what the request itself may block for.
pub const ANSWER_GRACE_S: u64 = 5;

/// Sends one request and reads its answer, from synchronous code (the CLI and the hook).
/// `blocks_for_s` is how long the daemon may hold the request open (`await_signal`); the read
/// times out after that plus [`ANSWER_GRACE_S`]. Async code calls [`call_async`].
pub fn call(endpoint: &Endpoint, request: &Request, blocks_for_s: u64) -> Result<Value, String> {
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err("ipc::call from inside an async runtime; use ipc::call_async".into());
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(call_async(endpoint.clone(), request.clone(), blocks_for_s))
}

/// How a daemon's answer begins that does not know a request, as an older one may not.
pub const NOT_A_REQUEST: &str = "not a request";

/// One request and its answer over `endpoint`; see [`call`].
pub async fn call_async<T: Transport>(
    endpoint: T,
    request: Request,
    blocks_for_s: u64,
) -> Result<Value, String> {
    let stream = endpoint.connect().await.map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!("refusing {}: {e}", endpoint.describe()),
        _ => format!(
            "the sw-mcp daemon is not running ({}: {e}); start it with `sw-mcp daemon`",
            endpoint.describe()
        ),
    })?;
    // The write half stays open until the answer is read: the daemon takes a hang-up as the
    // client giving up.
    let (read, mut write) = tokio::io::split(stream);
    // A request can hold a key (`WakeRequest::Set`).
    let line = serde_json::to_string(&request).map_err(|e| e.to_string())?;
    let mut line = zeroize::Zeroizing::new(line);
    line.push('\n');
    write
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let wait = Duration::from_secs(blocks_for_s.saturating_add(ANSWER_GRACE_S));
    let mut answer = String::new();
    tokio::time::timeout(wait, BufReader::new(read).read_line(&mut answer))
        .await
        .map_err(|_| format!("no answer from the daemon within {}s", wait.as_secs()))?
        .map_err(|e| format!("no answer from the daemon: {e}"))?;
    let reply: Reply =
        serde_json::from_str(&answer).map_err(|e| format!("the daemon's answer: {e}"))?;
    reply.into_result()
}
