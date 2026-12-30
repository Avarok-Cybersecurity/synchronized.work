//! Which event a waiter is handed. A note for some agents of this Device alone is handed to
//! those and nobody else; what came of a note goes to the agent that wrote it.

use std::collections::BTreeSet;

use super::state::{EventKind, EventRec, PadState, Received};

/// Who waits: neither is known of a person at a terminal, or of a session from before names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Waiting<'a> {
    /// The id a session announces its work under.
    pub agent: Option<&'a str>,
    /// The name it goes by.
    pub name: Option<&'a str>,
}

impl Received {
    pub fn is_for(&self, name: Option<&str>) -> bool {
        self.for_agents.is_empty() || name.is_some_and(|n| self.for_agents.iter().any(|a| a == n))
    }
}

impl PadState {
    /// The first live event after `after` for `who`, while the agents named in `here` run. A
    /// `Note` is handed to every waiter it is for until this Device's Person acks it, an `Offer`
    /// until it is answered, any other event once. A nameless waiter hears what concerns a named agent too, and takes it
    /// from that agent only if it does not run.
    pub fn next_for(
        &mut self,
        after: u64,
        who: Waiting<'_>,
        here: &BTreeSet<String>,
    ) -> Option<EventRec> {
        let received = &self.received;
        let live = |e: &EventRec| match e.kind {
            EventKind::Note => received
                .get(&e.note_id)
                .is_some_and(|n| !n.acked && n.is_for(who.name)),
            // Taking an offer takes a name, so nobody without one is handed it.
            EventKind::Offer => who.name.is_some(),
            _ => !e.consumed,
        };
        let concerns = |e: &EventRec| match (&e.about, who.name) {
            (None, _) => true,
            (Some(about), Some(name)) => about == name,
            (Some(_), None) => true,
        };
        let event = self.events.iter_mut().find(|e| {
            e.cursor > after
                && (e.agent.is_none() || e.agent.as_deref() == who.agent)
                && concerns(e)
                && live(e)
        })?;
        let left = |a: &String| who.name.is_none() && here.contains(a);
        let stays = matches!(event.kind, EventKind::Note | EventKind::Offer);
        if !stays && !event.about.as_ref().is_some_and(left) {
            event.consumed = true;
        }
        Some(event.clone())
    }
}
