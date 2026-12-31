//! The first-run states (design §7.5) and, for each, its copy and its next action.

use crate::copy;
use crate::link::{CodeEntry, Refused};
pub use crate::next_action::NextAction;
use crate::painter::FrameError;
use crate::refusal::OpenRefusal;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// Opening the transport (or reading the saved link first).
    Connecting,
    /// No link for this node in `storage.user`: the link-code entry.
    NeedsLink(LinkScreen),
    /// Linked, nothing to draw.
    Empty(EmptyReason),
    /// The live tree.
    Live,
    Error(AppError),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkScreen {
    pub entry: CodeEntry,
    /// The receipt id of the redeem in flight.
    pub pending: Option<[u8; 32]>,
    /// The node refused the last code.
    pub refused: Option<Refused>,
    /// What was entered is no whole code; nothing was sent.
    pub incomplete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyReason {
    /// The link bound no Project to this node.
    NoProject,
    /// Not linked, and signed in for the conversation: the node takes no code from the app then.
    SignedIn,
    /// Subscribed; no Task is visible yet.
    NothingYet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    /// Neither `citadel.session` nor `net.host` is granted.
    NoTransport,
    /// The open answered `no_identity` (this workspace account has no Citadel identity) and
    /// the `net.host` long-poll is not granted, failed, or has no saved link to follow.
    NoIdentity,
    /// The fallback was chosen, but this node was never linked.
    NotLinkedOnFallback,
    SessionClosed {
        reason: String,
    },
    OpenFailed {
        reason: String,
    },
    Wire,
    Send {
        reason: String,
    },
    Receive {
        reason: String,
    },
    /// The fold could not be made into a tree (a defect, shown rather than hidden).
    Tree {
        reason: String,
    },
    Http {
        status: u16,
    },
    HttpFailed {
        reason: String,
    },
    Storage {
        reason: String,
    },
    Frame(FrameError),
}

impl AppError {
    /// The actions its screen offers, primary first.
    pub fn actions(&self) -> Vec<NextAction> {
        match self {
            Self::NoTransport | Self::NotLinkedOnFallback => vec![NextAction::OpenSite],
            Self::NoIdentity | Self::OpenFailed { .. } => {
                vec![NextAction::Retry, NextAction::OpenSite]
            }
            Self::SessionClosed { .. }
            | Self::Wire
            | Self::Send { .. }
            | Self::Receive { .. }
            | Self::Tree { .. }
            | Self::Http { .. }
            | Self::HttpFailed { .. }
            | Self::Storage { .. }
            | Self::Frame(_) => vec![NextAction::Retry],
        }
    }

    /// The `net.host` long-poll could not stand in: after a `no_identity` refusal these are
    /// shown as [`AppError::NoIdentity`], the cause the member can act on.
    pub fn is_fallback_failure(&self) -> bool {
        match self {
            Self::NotLinkedOnFallback | Self::Http { .. } | Self::HttpFailed { .. } => true,
            Self::NoTransport
            | Self::NoIdentity
            | Self::SessionClosed { .. }
            | Self::OpenFailed { .. }
            | Self::Wire
            | Self::Send { .. }
            | Self::Receive { .. }
            | Self::Tree { .. }
            | Self::Storage { .. }
            | Self::Frame(_) => false,
        }
    }

    /// Its own title for what is missing rather than broken; the error title otherwise.
    pub fn title(&self) -> &'static str {
        match self {
            Self::NoIdentity => copy::NO_IDENTITY_TITLE,
            Self::NoTransport
            | Self::NotLinkedOnFallback
            | Self::SessionClosed { .. }
            | Self::OpenFailed { .. }
            | Self::Wire
            | Self::Send { .. }
            | Self::Receive { .. }
            | Self::Tree { .. }
            | Self::Http { .. }
            | Self::HttpFailed { .. }
            | Self::Storage { .. }
            | Self::Frame(_) => copy::ERROR_TITLE,
        }
    }

    /// Drawn as a failure: everything under the error title. Nothing is wrong when something
    /// is only missing, so that screen is drawn in the calm tone.
    pub fn is_failure(&self) -> bool {
        self.title() == copy::ERROR_TITLE
    }

    /// Whether trying again later may do without anybody having done anything.
    pub fn may_pass(&self) -> bool {
        match self {
            Self::SessionClosed { .. }
            | Self::Send { .. }
            | Self::Http { .. }
            | Self::HttpFailed { .. } => true,
            Self::OpenFailed { reason } => OpenRefusal::of(reason).may_pass(),
            Self::NoTransport
            | Self::NoIdentity
            | Self::NotLinkedOnFallback
            | Self::Wire
            | Self::Receive { .. }
            | Self::Tree { .. }
            | Self::Storage { .. }
            | Self::Frame(_) => false,
        }
    }

    /// What happened, as one whole sentence.
    pub fn what_happened(&self) -> String {
        let first = self.lines().into_iter().next().unwrap_or_default();
        match first.strip_suffix(':') {
            Some(said) => format!("{said}."),
            None => first,
        }
    }

    /// What follows [`Self::what_happened`]: a reason, and what to do.
    pub fn advice(&self) -> Vec<String> {
        let lines = self.lines();
        match lines.split_first() {
            Some((first, [reason, rest @ ..])) if first.ends_with(':') => {
                let reason = format!("{} {reason}.", copy::REFUSED_DETAIL);
                [reason].into_iter().chain(rest.iter().cloned()).collect()
            }
            Some((_, rest)) => rest.to_vec(),
            None => Vec::new(),
        }
    }

    /// The paragraphs under the title.
    pub fn lines(&self) -> Vec<String> {
        let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
        let with = |head: &str, tail: String| {
            vec![head.to_owned(), tail, copy::ERROR_NEXT_RETRY.to_owned()]
        };
        match self {
            Self::NoTransport => own(copy::ERROR_NO_TRANSPORT),
            Self::NoIdentity => own(copy::NO_IDENTITY_BODY),
            Self::NotLinkedOnFallback => own(copy::ERROR_NOT_LINKED_FALLBACK),
            Self::SessionClosed { reason } => with(copy::ERROR_SESSION_CLOSED, reason.clone()),
            Self::OpenFailed { reason } => {
                let refusal = OpenRefusal::of(reason);
                let mut lines: Vec<String> = own(refusal.lines());
                if refusal == OpenRefusal::Other {
                    lines.push(format!("{} {reason}", copy::REFUSED_DETAIL));
                }
                lines
            }
            Self::Wire => own(&[copy::ERROR_WIRE, copy::ERROR_NEXT_RETRY]),
            Self::Send { reason } => with(copy::ERROR_SEND, reason.clone()),
            Self::Receive { reason } => with(copy::ERROR_RECEIVE, reason.clone()),
            Self::Tree { reason } => with(copy::ERROR_TREE, reason.clone()),
            Self::Http { status } => with(copy::ERROR_HTTP, format!("status {status}")),
            Self::HttpFailed { reason } => with(copy::ERROR_HTTP_FAILED, reason.clone()),
            Self::Storage { reason } => with(copy::ERROR_STORAGE, reason.clone()),
            Self::Frame(e) => with(copy::ERROR_FRAME, format!("{e:?}")),
        }
    }
}

impl Screen {
    /// The actions the screen offers, primary first (Enter triggers the primary one).
    pub fn actions(&self) -> Vec<NextAction> {
        match self {
            Self::Connecting | Self::Live => Vec::new(),
            Self::NeedsLink(l) if l.pending.is_some() => Vec::new(),
            Self::NeedsLink(_) => vec![NextAction::SubmitCode, NextAction::OpenSite],
            Self::Empty(EmptyReason::NoProject) => {
                vec![NextAction::EnterLinkCode, NextAction::OpenSite]
            }
            Self::Empty(EmptyReason::SignedIn | EmptyReason::NothingYet) => {
                vec![NextAction::OpenSite]
            }
            Self::Error(e) => e.actions(),
        }
    }
}
