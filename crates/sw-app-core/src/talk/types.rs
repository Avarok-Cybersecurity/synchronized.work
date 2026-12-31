//! What the conversation is told, and what it asks of the App.

use citadel_app_sdk_types::calls::conversation::{
    ConversationAside, ConversationCard, ConversationEvent, ConversationFace, ConversationLook,
    ConversationRow,
};
use citadel_identity::MlDsa65Pk;
use sw_model::Cid;
use sw_protocol::signed::SwMessage;

use crate::next_action::NextAction;

/// Where and as whom this app signs in (the allowlist of `sign-in-with-citadel.md` §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInConfig {
    pub issuer: String,
    /// The key the issuer signs with.
    pub issuer_key: MlDsa65Pk,
    /// The host that takes a code to the issuer.
    pub through: String,
    pub return_url: String,
    /// What the person's other Devices call this app.
    pub device_name: String,
}

/// The answer to a code: its status and body, or why there is none.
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
    /// The project's board: `None` while its tree is there, else what is shown for it.
    Board(Option<Box<ConversationCard>>),
    /// Something [`Talk::takes`].
    Message(SwMessage),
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
    /// `POST /sign-in/complete` with this JSON.
    Complete(Vec<u8>),
    Send(Vec<u8>),
    /// What is shown, and how it is dressed where the page draws looks.
    Show(Box<ConversationFace>, Option<Box<ConversationLook>>),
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
    /// They chose an action of the board's card, with its field's text where it has one.
    OnBoard {
        action: NextAction,
        text: Option<String>,
    },
    /// A defect or a refused message, for the host's log.
    Log(String),
}
