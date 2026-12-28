//! What the conversation is told, and what it asks of the App.

use citadel_app_sdk_types::calls::conversation::{
    ConversationAside, ConversationEvent, ConversationFace, ConversationRow,
};
use sw_model::Cid;
use sw_protocol::signed::SwMessage;

/// Where and as whom this app signs in (the allowlist of `sign-in-with-citadel.md` §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInConfig {
    pub issuer: String,
    pub return_url: String,
    /// What the person's other Devices call this app.
    pub device_name: String,
}

/// A request to the issuer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// `GET /.well-known/citadel`
    WellKnown,
    /// `POST /sign-in/complete` with this JSON.
    Complete(Vec<u8>),
}

/// The issuer's answer: its status and body, or why there is none.
pub type Answered = Result<(u16, Vec<u8>), String>;

#[derive(Debug, Clone, PartialEq)]
pub enum In {
    /// What `storage.local` holds under `key`.
    Kept {
        key: &'static str,
        value: Result<Option<Vec<u8>>, String>,
    },
    /// The session is up, as this account, and has been greeted.
    Online {
        cid: Cid,
    },
    /// `why`: it stays down until the person asks for it.
    Offline {
        why: Option<String>,
    },
    /// `storage.local` did not take a write.
    NotKept {
        key: &'static str,
        reason: String,
    },
    /// `storage.local` did not delete a key.
    NotForgotten {
        reason: String,
    },
    /// The linked project's tasks changed.
    Tasks(ConversationAside),
    /// Something [`Talk::takes`].
    Message(SwMessage),
    WellKnown(Answered),
    Completed(Answered),
    Did(ConversationEvent),
    /// This many milliseconds passed (while [`Talk::wants_frames`]).
    Tick(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Read(&'static str),
    Write(&'static str, Vec<u8>),
    Forget(&'static str),
    Call(Call),
    Send(Vec<u8>),
    Show(Box<ConversationFace>),
    Rows {
        put: Vec<ConversationRow>,
        gone: Vec<String>,
    },
    /// The page took a send, or why it did not go.
    Answer {
        send: u32,
        refused: Option<String>,
    },
    /// Open the session again.
    Reconnect,
    /// The person asked for the project's board.
    Board,
    /// A defect or a refused message, for the host's log.
    Log(String),
}
