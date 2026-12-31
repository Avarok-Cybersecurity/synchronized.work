//! Handing events to whoever waits for them.

use serde_json::json;
use sw_protocol::agent::AgentName;

use super::pad::PadWaiter;
use super::{Daemon, now_ms};
use crate::ipc::Reply;
use crate::pad::event::render;
use crate::pad::wake::Waiting;

impl Daemon {
    /// The name `w` waits under: its own, or that of the session it waits for.
    pub(super) fn waits_as(&self, w: &PadWaiter, now: u64) -> Option<AgentName> {
        let known = || self.here.name_of(w.agent.as_ref()?, now);
        w.name.clone().or_else(known)
    }

    /// Answers every waiter that has an event, or whose time is up.
    pub(crate) fn wake_pad(&mut self) {
        let now = now_ms();
        let own = self.own_id();
        let mut changed = false;
        self.pad_waiters.retain(|w| !w.reply.is_closed());
        let here = self.names_here();
        for w in std::mem::take(&mut self.pad_waiters) {
            let event = {
                let name = self.waits_as(&w, now);
                let who = Waiting {
                    agent: w.agent.as_deref(),
                    name: name.as_ref().map(AgentName::as_str),
                };
                self.pad.next_for(w.after, who, &here)
            };
            changed |= event.is_some();
            match event.and_then(|rec| render(&self.pad, &rec, &own)) {
                Some(e) => match serde_json::to_value(&e) {
                    Ok(v) => {
                        let name = self.waits_as(&w, now);
                        // One that hung up at this moment was handed nothing.
                        if w.reply.send(Reply::Ok(v)).is_ok() {
                            self.took(name.as_ref(), e.cursor, now);
                        }
                    }
                    Err(err) => drop(w.reply.send(Reply::Error(err.to_string()))),
                },
                None if now >= w.deadline_ms => {
                    let _ = w
                        .reply
                        .send(Reply::Ok(json!({"timeout": true, "cursor": w.after})));
                }
                None => self.pad_waiters.push(w),
            }
        }
        self.note_listeners(now);
        for ask in std::mem::take(&mut self.pad_asks) {
            if now >= ask.deadline_ms {
                let _ = ask.reply.send(Reply::Error(
                    "the node did not answer the directory request".into(),
                ));
            } else {
                self.pad_asks.push(ask);
            }
        }
        if changed {
            self.save_pad();
        }
    }
}
