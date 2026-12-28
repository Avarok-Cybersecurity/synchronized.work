//! What an agent calls itself, and how a note says which agent it is from and for. Only the
//! Device is proven; a name is its agent's own word, so it is short, plain ASCII and never
//! decides anything but who is shown a note.
//!
//! Both are references of the sealed text, so a reader that does not know them still shows
//! the note: `sw-from:<device>#<tag>/<agent>` and `sw-to:<device>#<tag>/<agent>`, where `tag`
//! is the first 8 hex digits of the Device's `kid`.

use std::fmt;
use std::str::FromStr;

use data_encoding::HEXLOWER;
use sw_crypto::Kid;

use crate::payload::PadText;

pub const NAME_BYTES: usize = 32;
const DEVICE_BYTES: usize = 64;
const TAG_BYTES: usize = 4;
const FROM: &str = "sw-from:";
const TO: &str = "sw-to:";
/// Who has no usable name of its own.
const NAMELESS: &str = "agent";
/// What clients call themselves over MCP, and the name people know them by.
const KNOWN: [(&str, &str); 3] = [
    ("claude-code", "claude"),
    ("cursor-vscode", "cursor"),
    ("gemini-cli", "gemini"),
];

/// Lowercase ASCII letters, digits, `-` and `_`, beginning with a letter or digit.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AgentName(String);

fn plain(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit()
}

impl AgentName {
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let ok = bytes.first().is_some_and(|b| plain(*b))
            && bytes.len() <= NAME_BYTES
            && bytes.iter().all(|b| plain(*b) || matches!(b, b'-' | b'_'));
        ok.then(|| Self(text.to_owned()))
    }

    /// The name for a client that says it is `client`: whatever is not allowed in a name
    /// becomes `-`, and nothing usable becomes `agent`.
    pub fn from_client(client: &str) -> Self {
        let mut name = String::new();
        for c in client.chars().map(|c| c.to_ascii_lowercase()) {
            let fits = u8::try_from(c).is_ok_and(|b| plain(b) || b == b'_');
            if fits {
                name.push(c);
            } else if !name.ends_with('-') {
                name.push('-');
            }
        }
        let name = name.trim_matches(['-', '_']);
        let name = name.strip_suffix("-mcp-client").unwrap_or(name);
        let known = KNOWN.iter().find(|(said, _)| *said == name);
        let name = known.map_or(name, |(_, short)| *short);
        let short = name.get(..NAME_BYTES).unwrap_or(name);
        let short = short.trim_end_matches(['-', '_']);
        Self::parse(short).unwrap_or_else(|| Self(NAMELESS.to_owned()))
    }

    /// The `n`th agent of this name: itself, then `name-2`, `name-3`, …
    pub fn numbered(&self, n: usize) -> Self {
        if n <= 1 {
            return self.clone();
        }
        let end = format!("-{n}");
        let keep = self.0.len().min(NAME_BYTES - end.len());
        Self(format!("{}{end}", &self.0[..keep]))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for AgentName {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text).ok_or(
            "an agent's name is 1 to 32 of a-z, 0-9, - and _, beginning with a letter or a digit",
        )
    }
}

impl fmt::Display for AgentName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn tag(kid: &Kid) -> String {
    HEXLOWER.encode(&kid[..TAG_BYTES])
}

/// An agent on a Device, as a reference names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAt {
    pub device: String,
    pub tag: String,
    pub agent: AgentName,
}

impl AgentAt {
    pub fn new(device: &str, kid: &Kid, agent: AgentName) -> Self {
        Self {
            device: device.to_owned(),
            tag: tag(kid),
            agent,
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let (device, rest) = text.split_once('#')?;
        let (tag, agent) = rest.split_once('/')?;
        let slug = (1..=DEVICE_BYTES).contains(&device.len())
            && device.bytes().all(|b| plain(b) || b == b'-');
        let hex = tag.len() == 2 * TAG_BYTES && HEXLOWER.decode(tag.as_bytes()).is_ok();
        (slug && hex).then_some(Self {
            device: device.to_owned(),
            tag: tag.to_owned(),
            agent: AgentName::parse(agent)?,
        })
    }
}

impl fmt::Display for AgentAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}/{}", self.device, self.tag, self.agent)
    }
}

/// The agents a text names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub from: Option<AgentAt>,
    pub to: Vec<AgentAt>,
}

impl PadText {
    /// Whether a reference already says who it is from or for, which only this module writes.
    pub fn names_agents(&self) -> bool {
        self.refs
            .iter()
            .any(|r| r.starts_with(FROM) || r.starts_with(TO))
    }

    pub fn naming(mut self, named: &Named) -> Self {
        let to = named.to.iter().map(|a| format!("{TO}{a}"));
        self.refs
            .extend(named.from.iter().map(|a| format!("{FROM}{a}")));
        self.refs.extend(to);
        self
    }

    /// The text without those references, and the agents they name. `writer` is the Device
    /// that signed it: a name said to be on another one is not taken.
    pub fn named(mut self, writer: &Kid) -> (Self, Named) {
        let mut named = Named::default();
        self.refs.retain(|r| {
            if let Some(from) = r.strip_prefix(FROM) {
                let from = AgentAt::parse(from).filter(|a| a.tag == tag(writer));
                named.from = named.from.take().or(from);
            } else if let Some(to) = r.strip_prefix(TO) {
                named.to.extend(AgentAt::parse(to));
            } else {
                return true;
            }
            false
        });
        (self, named)
    }
}
