//! What `pad.json` keeps: notes, acks and events. A field added after 0.2.0 has a serde
//! default, so the file an older version wrote still loads.

use serde::{Deserialize, Serialize};

/// One Device of a Person, where a note is acknowledged per Device.
pub fn device_party(id_fp: &str, cid: u64) -> String {
    format!("{id_fp}/{cid}")
}

/// The Person of a party, whichever form it has.
pub fn person_of(party: &str) -> &str {
    party.split('/').next().unwrap_or(party)
}

/// What kind of Device a sender's is, by what it signed in for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Machine,
    /// This one: another agent here wrote it.
    ThisMachine,
    /// The synchronized.work app. What it writes is never a hand-off.
    App,
}

/// A sender as its proof bound it: Person, Device, and the Device's sealing key (base64url).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sender {
    pub id_fp: String,
    pub device_cid: u64,
    /// The Device's own name, as the issuer signed it.
    #[serde(default)]
    pub device: Option<String>,
    pub seal_pk: String,
    /// Its signing key's id, which a sign-out names.
    #[serde(default)]
    pub kid: Option<String>,
    /// Absent in what 0.4.0 stored: not known to be a machine, so not trusted as one.
    #[serde(default)]
    pub device_kind: Option<DeviceKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Received {
    pub project: String,
    pub from: Sender,
    pub body: String,
    pub refs: Vec<String>,
    /// The note's `iat` and `exp`.
    pub at: u64,
    pub exp: u64,
    /// When this Device accepted it (the local rate counts these).
    pub received_at: u64,
    pub acked: bool,
    /// The project's owner is known to have let the sender in. Otherwise the node alone says so.
    #[serde(default)]
    pub confirmed: bool,
    /// The agents here it is for alone; empty: whoever runs here.
    #[serde(default)]
    pub for_agents: Vec<String>,
    /// What the agent that wrote it calls itself.
    #[serde(default)]
    pub from_agent: Option<String>,
    /// The agent here that acknowledged it.
    #[serde(default)]
    pub answered_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AckRec {
    /// The acker as [`Sent::to`] lists it.
    pub by: String,
    #[serde(default)]
    pub device: Option<String>,
    /// Absent: a machine's, as every acknowledgement is.
    #[serde(default)]
    pub device_kind: Option<DeviceKind>,
    /// What the agent that acknowledged calls itself.
    #[serde(default)]
    pub agent: Option<String>,
    pub at: u64,
    pub reply: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub project: String,
    /// Who owes an ack: each Person it was sealed to or, for a note to one's own Devices, each
    /// Device ([`device_party`]).
    pub to: Vec<String>,
    pub body: String,
    pub refs: Vec<String>,
    pub at: u64,
    pub exp: u64,
    pub acks: Vec<AckRec>,
    /// The agent here that wrote it.
    #[serde(default)]
    pub agent: Option<String>,
    /// The node's receipt: `None` until it arrives.
    pub stored: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// A verified note for this Device's Person.
    Note,
    /// A verified ack of a note this Device sent.
    Ack,
    /// The node refused a note or ack this Device sent.
    Refused,
    /// Someone spent an invite to one of this Person's projects (a `NOTIFY` from the node).
    JoinRequested,
    /// A person was admitted to a project: this Person, or someone joining theirs.
    Joined,
    /// Another agent announced work that collides with this agent's.
    Overlap,
    /// One of this Person's Devices was added to their account.
    DeviceAdded,
    /// One of this Person's Devices was signed out.
    DeviceSignedOut,
    /// Another of this Person's Devices changed who is in a project they own.
    MembersChanged,
    /// A job offered to an agent here; there until it is answered.
    Offer,
    /// Anything else about a hand-off (`crate::hand`).
    Handoff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRec {
    pub cursor: u64,
    pub kind: EventKind,
    pub note_id: String,
    /// The acker (`Ack`), the refusal reason (`Refused`), the node's text (a join event) or what
    /// is told of a hand-off (`crate::hand::news::Told`).
    pub detail: Option<String>,
    /// A join event's subject: the project or Task name, as the node reports it.
    pub subject: Option<String>,
    /// The one agent this event is for; absent for all of them.
    #[serde(default)]
    pub agent: Option<String>,
    /// The name of the agent whose note or acknowledgement it is about.
    #[serde(default)]
    pub about: Option<String>,
    /// An `Ack` or `Refused` already handed to a waiter. A `Note` stays live until acked.
    pub consumed: bool,
    pub exp: u64,
}

/// A Device of this Person's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnDevice {
    pub name: String,
    /// Its ENROL (base64url), which an order to sign it out carries.
    pub proof: String,
}

/// One that was signed out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedOut {
    /// The `kid` of the Device that ordered it.
    pub by: String,
    pub proof: String,
}
