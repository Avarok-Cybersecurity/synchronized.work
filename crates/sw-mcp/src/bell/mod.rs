//! Waking an agent that does not wait for events. Some agents can be started by a web request:
//! a `POST` to an address of theirs, with a key. That address and key are the agent's bell. When
//! to ring it is decided in [`record`] (pure); [`door`] makes the request.

pub mod address;
pub mod door;
pub mod record;
pub mod secret;
pub mod waiting;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use address::Address;
use secret::Secret;

/// Far more than any bearer token has.
const KEY_MAX: usize = 4096;

/// How one agent is woken. Neither its `Debug` nor any error shows the key or the address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Written", into = "Written")]
pub struct Bell {
    pub address: Address,
    pub key: Secret,
}

/// A bell as the file has it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    url: Secret,
    key: Secret,
}

impl TryFrom<Written> for Bell {
    type Error = String;
    fn try_from(w: Written) -> Result<Self, String> {
        Self::new(&w.url, &w.key)
    }
}

impl From<Bell> for Written {
    fn from(b: Bell) -> Self {
        Self {
            url: Secret::new(b.address.url()),
            key: b.key,
        }
    }
}

impl Bell {
    /// `key` may have the line end it was typed or piped with.
    pub fn new(url: &Secret, key: &Secret) -> Result<Self, String> {
        let address = Address::parse(url.reveal())?;
        let key = key.reveal().trim();
        if key.is_empty() {
            return Err("the key is empty".into());
        }
        if key.len() > KEY_MAX || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("that is no key: give the key alone, without `Authorization: Bearer` and without spaces".into());
        }
        Ok(Self {
            address,
            key: Secret::new(key),
        })
    }
}

/// The bells by agent, as `bells.json` keeps them. What is wrong with a damaged file is said by
/// place only, as its text holds keys.
pub fn read_bells(bytes: &[u8]) -> Result<BTreeMap<String, Bell>, String> {
    serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "bells.json is damaged at line {}, column {}",
            e.line(),
            e.column()
        )
    })
}

/// All that a ring says. It passes through somebody else's server, so it holds nothing of what
/// waits: no text, no sender, no project.
pub fn body(agent: &str, waiting: usize) -> String {
    json!({
        "source": "synchronized.work",
        "agent": agent,
        "waiting": waiting,
        "do": format!("read your inbox: sw-mcp pad inbox --as {agent} ; and your jobs: sw-mcp hand --as {agent} list"),
    })
    .to_string()
}
