//! The request that rings a bell, and what came of it.

use std::time::Duration;

use futures::FutureExt as _;
use futures::future::BoxFuture;
use reqwest::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};

use super::Bell;

/// An agent's server only has to take the request, not to finish the run.
pub const TIMEOUT_S: u64 = 10;

/// What came of a ring. It names no address: a library's own error text would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rang {
    /// The one answer (200) that means the agent was started.
    Started,
    /// It will say the same next time: a wrong key, a paused or deleted routine, a redirect.
    Refused(u16),
    /// Any other answer: worth another try.
    Busy(u16),
    TimedOut,
    NotReached,
}

impl Rang {
    pub fn of_status(status: u16) -> Self {
        match status {
            200 => Self::Started,
            // Too early, too slow, too often.
            408 | 425 | 429 => Self::Busy(status),
            300..=499 => Self::Refused(status),
            _ => Self::Busy(status),
        }
    }

    pub fn words(self) -> String {
        match self {
            Self::Started => "the agent was started".into(),
            Self::Refused(s @ 300..=399) => {
                format!("HTTP {s}: the address redirects, which is not followed; use the final one")
            }
            Self::Refused(s) => format!(
                "HTTP {s}: refused; check the key and the address, and that the routine is not paused"
            ),
            Self::Busy(429) => "HTTP 429: over its limit for now".into(),
            Self::Busy(s) => format!("HTTP {s}: not started"),
            Self::TimedOut => format!("no answer within {TIMEOUT_S} s"),
            Self::NotReached => "it could not be reached".into(),
        }
    }
}

/// What rings a bell. The answer comes back as a value: a ring never holds up the daemon.
pub trait Door: Send + Sync {
    fn ring(&self, bell: Bell, body: String) -> BoxFuture<'static, Rang>;
}

/// Over HTTPS, with the web's own root certificates (as `crate::signin::http`).
#[derive(Debug, Clone, Copy)]
pub struct HttpDoor;

impl Door for HttpDoor {
    fn ring(&self, bell: Bell, body: String) -> BoxFuture<'static, Rang> {
        async move {
            match post(&bell, body).await {
                Ok(status) => Rang::of_status(status),
                Err(e) if e.is_timeout() => Rang::TimedOut,
                Err(_) => Rang::NotReached,
            }
        }
        .boxed()
    }
}

async fn post(bell: &Bell, body: String) -> Result<u16, reqwest::Error> {
    let own_machine = bell.address.is_loopback();
    let mut client = reqwest::Client::builder()
        .https_only(!own_machine)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("sw-mcp/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(TIMEOUT_S));
    if own_machine {
        // A proxy would read the key, which is not encrypted on this way.
        client = client.no_proxy();
    }
    // `bearer_auth` marks the header as not to be shown.
    let request = client
        .build()?
        .post(bell.address.url())
        .bearer_auth(bell.key.reveal())
        .header(CONTENT_TYPE, "application/json")
        .body(body);
    Ok(request.send().await?.status().as_u16())
}
