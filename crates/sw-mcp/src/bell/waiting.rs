//! What waits here for one agent (pure).

use std::collections::BTreeSet;

use crate::pad::state::{EventKind, EventRec, PadState};

/// What an agent was shown when it looked by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    /// `pad inbox`: the notes, and what came of its own.
    Inbox,
    /// `hand list`.
    Hands,
}

impl Looked {
    pub fn shows(self, kind: EventKind) -> bool {
        match self {
            Self::Inbox => matches!(kind, EventKind::Note | EventKind::Ack | EventKind::Refused),
            Self::Hands => matches!(kind, EventKind::Offer | EventKind::Handoff),
        }
    }
}

/// Whether an event stays until it is dealt with, however often it was shown.
pub fn stays(kind: EventKind) -> bool {
    matches!(kind, EventKind::Note | EventKind::Offer)
}

/// The events for the agent `name` and nobody else that nobody has dealt with: a note to it that
/// is not acknowledged, an offer to it, and news of its own notes and jobs. What is for everyone
/// is not among them, nor is an overlap: that is for a session at work.
pub fn waiting<'a>(
    pad: &'a PadState,
    name: &'a str,
    now_ms: u64,
) -> impl Iterator<Item = &'a EventRec> {
    pad.events.iter().filter(move |e| {
        let its_own = e.about.as_deref() == Some(name);
        e.exp > now_ms
            && match e.kind {
                EventKind::Note => pad.received.get(&e.note_id).is_some_and(|n| {
                    !n.acked && n.exp > now_ms && n.for_agents.iter().any(|a| a == name)
                }),
                EventKind::Offer => its_own,
                EventKind::Ack | EventKind::Refused | EventKind::Handoff => its_own && !e.consumed,
                _ => false,
            }
    })
}

/// The cursors of `events`.
pub fn cursors<'a>(events: impl Iterator<Item = &'a EventRec>) -> BTreeSet<u64> {
    events.map(|e| e.cursor).collect()
}
