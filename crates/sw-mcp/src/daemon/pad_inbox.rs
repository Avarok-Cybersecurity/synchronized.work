//! What waits here and what was sent. An agent is shown its own notes and those for whoever
//! runs here; of the others only that they are there. The person at the terminal sees all.

use serde_json::{Value, json};
use sw_protocol::agent::AgentName;

use super::Daemon;
use crate::pad::event::render;
use crate::pad::state::{EventKind, EventRec, Sent};
use crate::pad::words::refused;

impl Daemon {
    pub(super) fn pad_inbox(&self, project: Option<&str>, who: Option<&AgentName>) -> Value {
        let keep = |p: &str| project.is_none_or(|want| want == p);
        let (own, here) = (self.own_id(), self.names_here());
        let name = who.map(AgentName::as_str);
        let (mut pending, mut others) = (Vec::new(), Vec::new());
        for rec in self.pad.events.iter().filter(|e| e.kind == EventKind::Note) {
            let note = self.pad.received.get(&rec.note_id);
            let Some(n) = note.filter(|n| !n.acked && keep(&n.project)) else {
                continue;
            };
            if name.is_none() || n.is_for(name) {
                pending.extend(render(&self.pad, rec, &own));
                continue;
            }
            others.push(json!({
                "note_id": rec.note_id, "for": n.for_agents, "at": n.at, "expires_at": n.exp,
                "running_now": n.for_agents.iter().any(|a| here.contains(a)),
            }));
        }
        let mine = |s: &&Sent| name.is_none() || s.agent.is_none() || s.agent.as_deref() == name;
        let sent = self.pad.sent.iter().filter(|(_, s)| keep(&s.project));
        let why = |id: &str| {
            let mut told = self.pad.events.iter().rev();
            let of = |e: &&EventRec| e.kind == EventKind::Refused && e.note_id == id;
            told.find(of)
                .map(|e| refused(e.detail.as_deref().unwrap_or_default()))
        };
        let sent: Vec<Value> = sent
            .filter(|(_, s)| mine(s))
            .map(|(id, s)| {
                json!({ "note_id": id, "project": s.project, "to": s.to, "by": s.agent,
                    "stored": s.stored,
                    "refused": (s.stored == Some(false)).then(|| why(id)), "acks": s.acks, "body": s.body })
            })
            .collect();
        json!({ "pending": pending, "for_other_agents": others, "sent": sent,
            "cursor": self.pad.next_cursor })
    }
}
