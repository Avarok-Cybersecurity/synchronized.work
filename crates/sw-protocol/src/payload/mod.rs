//! The message types and their payloads: 1–17 per the sw-wire contract §3, the developer
//! scratchpad's 18–22 ([`pad`]), joining by invitation, 23–24 ([`invite`]), and work boards and
//! signing a Device out, 25–26 ([`work`]), and the owner's member list, 27–28 ([`members`]).

mod coop;
pub mod invite;
pub mod members;
mod node;
pub mod pad;
mod signal;
mod status;
pub mod work;

pub use coop::{JoinAnswer, JoinRequest, Suggestion, TaskFields, TaskOp, TaskWrite};
pub use invite::{Invite, JoinPending, PendingJoin};
pub use members::{Joined, Members};
pub use node::{
    Enrol, EnrolOp, Event, EventBody, Link, LinkOp, Notify, PubKeys, Subscribe, SubscribeOp,
};
pub use pad::{
    ContentKey, KeyWrap, PadAck, PadDirectory, PadMember, PadNote, PadPolicy, PadReceipt, PadScope,
    PadSealed, PadText,
};
pub use signal::{ControlInner, ControlOp, PromptInner, PromptMode};
pub use status::{
    Ack, AckResult, Hello, HelloKind, Presence, ProgressEvent, ProgressItem, ProgressTail,
    StatusUpdate,
};
pub use work::{SignOut, WorkBoard, WorkItem, WorkText};

use ciborium::value::Value;

use crate::WireError;
use crate::sealed::Sealed;
use crate::wire::{Bytes, Wire};

/// Size and time limits (sw-wire contract §2, §3). The SSOT for every party.
pub mod limits {
    /// One whole message. The largest legitimate one (a note to 48 Devices) is under 120 KiB;
    /// the node stores messages as they came, in values of at most 128 KiB.
    pub const MESSAGE_BYTES: usize = 122 * 1024;
    pub const PROGRESS_EVENTS_PER_BATCH: usize = 64;
    pub const PROGRESS_BODY_BYTES: usize = 512;
    pub const TAIL_LINE_BYTES: usize = 512;
    pub const JOIN_NOTE_BYTES: usize = 280;
    pub const SUGGESTION_BYTES: usize = 2048;
    /// A `STATUS_UPDATE`'s `blockers`.
    pub const BLOCKERS_PER_STATUS: usize = 16;
    /// A `CONTROL refuse_join` reason.
    pub const REFUSAL_REASON_BYTES: usize = 280;
    pub const TASK_TITLE_BYTES: usize = 200;
    pub const TASK_DESCRIPTION_BYTES: usize = 4096;
    /// `join_policy.max_coworkers` is `1..=MAX_COWORKERS`.
    pub const MAX_COWORKERS: u16 = 64;
    /// `exp - iat` for 2, 3, 4, 5, 6 and 17.
    pub const LONG_LIFETIME_MS: u64 = 24 * 60 * 60 * 1000;
    /// `exp - iat` for every other signed type.
    pub const SHORT_LIFETIME_MS: u64 = 5 * 60 * 1000;
    /// How far in the future an `iat` may be.
    pub const MAX_CLOCK_SKEW_MS: u64 = 60 * 1000;
}

/// Which key must sign a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignerRole {
    /// The Person's portable identity (root) key: `ENROL` / `REVOKE`.
    Identity,
    /// `ENROL` by assertion: the enrolling Device's own key, named in the payload.
    EnrollingEndpoint,
    Device,
    Controller,
    /// Any enrolled Endpoint of the issuer.
    Endpoint,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Hello(Hello),
    StatusUpdate(StatusUpdate),
    ProgressEvent(ProgressEvent),
    Prompt(Sealed),
    Control(Sealed),
    Ack(Ack),
    Presence(Presence),
    JoinRequest(JoinRequest),
    JoinAnswer(JoinAnswer),
    TaskWrite(TaskWrite),
    Enrol(Enrol),
    Suggestion(Suggestion),
    Event(Event),
    Notify(Notify),
    Subscribe(Subscribe),
    Link(Link),
    ProgressTail(ProgressTail),
    PadNote(PadNote),
    PadAck(PadAck),
    PadPolicy(PadPolicy),
    PadDirectory(PadDirectory),
    PadReceipt(PadReceipt),
    Invite(Invite),
    JoinPending(JoinPending),
    WorkBoard(WorkBoard),
    SignOut(SignOut),
    Members(Members),
    Joined(Joined),
}

macro_rules! dispatch {
    ($($code:literal => $variant:ident($t:ty)),* $(,)?) => {
        impl Payload {
            /// The `typ` code.
            pub fn typ(&self) -> u8 {
                match self { $(Self::$variant(_) => $code),* }
            }
            pub fn to_value(&self) -> Value {
                match self { $(Self::$variant(p) => p.to_value()),* }
            }
            pub fn from_value(typ: u8, value: Value) -> Result<Self, WireError> {
                let payload = match typ {
                    $($code => Self::$variant(<$t>::from_value(value)?),)*
                    _ => return Err(WireError::UnknownCode("typ")),
                };
                payload.check_limits()?;
                Ok(payload)
            }
        }
    };
}

dispatch! {
    1 => Hello(Hello), 2 => StatusUpdate(StatusUpdate), 3 => ProgressEvent(ProgressEvent),
    4 => Prompt(Sealed), 5 => Control(Sealed), 6 => Ack(Ack), 7 => Presence(Presence),
    8 => JoinRequest(JoinRequest), 9 => JoinAnswer(JoinAnswer), 10 => TaskWrite(TaskWrite),
    11 => Enrol(Enrol), 12 => Suggestion(Suggestion), 13 => Event(Event), 14 => Notify(Notify),
    15 => Subscribe(Subscribe), 16 => Link(Link), 17 => ProgressTail(ProgressTail),
    18 => PadNote(PadNote), 19 => PadAck(PadAck), 20 => PadPolicy(PadPolicy),
    21 => PadDirectory(PadDirectory), 22 => PadReceipt(PadReceipt),
    23 => Invite(Invite), 24 => JoinPending(JoinPending),
    25 => WorkBoard(WorkBoard), 26 => SignOut(SignOut), 27 => Members(Members), 28 => Joined(Joined),
}

impl Payload {
    /// `None` for what travels unsigned in slot 2 (1, 7, 13, 14, 15, 21, 22, 24, `LINK_REDEEM`);
    /// otherwise the key that must sign. A signed message of an unsigned type and an
    /// unsigned message of a signed type are both refused.
    pub fn signer(&self) -> Option<SignerRole> {
        match self {
            Self::Hello(_) | Self::Presence(_) | Self::Event(_) | Self::Notify(_) => None,
            Self::Subscribe(_) | Self::PadDirectory(_) | Self::PadReceipt(_) => None,
            Self::JoinPending(_) => None,
            Self::Link(link) if link.op == LinkOp::Redeem => None,
            Self::Enrol(e) if e.assertion.is_some() => Some(SignerRole::EnrollingEndpoint),
            Self::Enrol(_) => Some(SignerRole::Identity),
            Self::StatusUpdate(_) | Self::ProgressEvent(_) | Self::Ack(_) => {
                Some(SignerRole::Device)
            }
            Self::ProgressTail(_) | Self::PadNote(_) | Self::PadAck(_) => Some(SignerRole::Device),
            Self::WorkBoard(_) | Self::SignOut(_) | Self::Members(_) | Self::Joined(_) => {
                Some(SignerRole::Device)
            }
            Self::PadPolicy(_) | Self::Invite(_) => Some(SignerRole::Endpoint),
            Self::Prompt(_) | Self::Control(_) => Some(SignerRole::Controller),
            // An owner answers from whichever Endpoint they are at: the answer is the same
            // signed decision as a `TASK_WRITE` tier change, and `sw-mcp` is a Device.
            Self::JoinAnswer(_) => Some(SignerRole::Endpoint),
            Self::JoinRequest(_) | Self::TaskWrite(_) | Self::Suggestion(_) | Self::Link(_) => {
                Some(SignerRole::Endpoint)
            }
        }
    }

    /// The longest `exp - iat` allowed.
    pub fn max_lifetime_ms(&self) -> u64 {
        match self.typ() {
            2 | 3 | 4 | 5 | 6 | 17 => limits::LONG_LIFETIME_MS,
            18 | 19 => pad::pad_limits::LIFETIME_MS,
            25 => work::board_limits::LIFETIME_MS,
            _ => limits::SHORT_LIFETIME_MS,
        }
    }

    /// The sender Device's ENROL by assertion, carried by what the node relays to other
    /// Devices, so each reader verifies the sender without trusting the node.
    pub fn carried_proof(&self) -> Option<&Bytes> {
        match self {
            Self::PadNote(n) => Some(&n.proof),
            Self::PadAck(a) => Some(&a.proof),
            Self::WorkBoard(b) => Some(&b.proof),
            Self::SignOut(s) => Some(&s.proof),
            Self::Members(m) => Some(&m.proof),
            Self::Joined(j) => Some(&j.proof),
            _ => None,
        }
    }

    /// Addressed to an Endpoint's CID (4, 5 → the Device; 6, 17 → the Controller) rather than
    /// to the node; the node relays these.
    pub fn addressed_to_endpoint(&self) -> bool {
        matches!(self.typ(), 4 | 5 | 6 | 17)
    }

    /// May travel over Citadel P2P (design §4.8); everything else is refused there.
    pub fn p2p_eligible(&self) -> bool {
        matches!(self.typ(), 3 | 4 | 5 | 6 | 17)
    }

    fn check_limits(&self) -> Result<(), WireError> {
        use limits::*;
        let over = |text: &str, max: usize| text.len() > max;
        let bad = match self {
            Self::ProgressEvent(p) => {
                p.events.len() > PROGRESS_EVENTS_PER_BATCH
                    || p.events.iter().any(|e| over(&e.body, PROGRESS_BODY_BYTES))
            }
            Self::ProgressTail(t) => over(&t.line, TAIL_LINE_BYTES),
            Self::StatusUpdate(s) => s.blockers.len() > BLOCKERS_PER_STATUS,
            Self::JoinRequest(j) => over(&j.note, JOIN_NOTE_BYTES),
            Self::Suggestion(s) => over(&s.text, SUGGESTION_BYTES),
            Self::Prompt(s) | Self::Control(s) => s.check_shape().is_err(),
            Self::Enrol(e) => return e.validate(),
            Self::Link(l) => return l.validate(),
            _ => false,
        };
        if bad {
            Err(WireError::Length("payload limit"))
        } else {
            Ok(())
        }
    }
}
