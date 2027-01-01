//! Ringing for the agents here that do not listen: what waits for each, the requests on their
//! way, and what came of them. When one is due is decided in [`crate::bell::record`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::json;
use sw_protocol::agent::AgentName;
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

use super::Daemon;
use crate::bell::door::{Door, HttpDoor, Rang};
use crate::bell::record::Record;
use crate::bell::waiting::{Looked, cursors, stays, waiting};
use crate::bell::{Bell, body, read_bells};
use crate::hand::text::Listens;
use crate::home::{Home, read_private, write_private};
use crate::ipc::Reply;

/// A request on its way, and who asked for it, if a person or an agent did.
struct Ringing {
    id: u64,
    asked: Option<oneshot::Sender<Reply>>,
}

pub(crate) struct Rung {
    agent: String,
    id: u64,
    rang: Rang,
}

pub(crate) struct BellDesk {
    pub(super) bells: BTreeMap<String, Bell>,
    pub(super) records: BTreeMap<String, Record>,
    door: Arc<dyn Door>,
    ringing: BTreeMap<String, Ringing>,
    last_id: u64,
    done: mpsc::UnboundedSender<Rung>,
    results: mpsc::UnboundedReceiver<Rung>,
}

impl BellDesk {
    pub(crate) fn load(home: &Home) -> Result<Self, String> {
        let bells = match read_private(&home.bells()).map_err(|e| e.to_string())? {
            Some(bytes) => read_bells(&Zeroizing::new(bytes))?,
            None => BTreeMap::new(),
        };
        let records = match read_private(&home.rings()).map_err(|e| e.to_string())? {
            Some(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("rings.json: {e}"))?
            }
            None => BTreeMap::new(),
        };
        let (done, results) = mpsc::unbounded_channel();
        Ok(Self {
            bells,
            records,
            door: Arc::new(HttpDoor),
            ringing: BTreeMap::new(),
            last_id: 0,
            done,
            results,
        })
    }

    pub(crate) async fn rung(&mut self) -> Option<Rung> {
        self.results.recv().await
    }

    pub(super) fn is_ringing(&self, agent: &str) -> bool {
        self.ringing.contains_key(agent)
    }

    /// What comes of a request already on its way concerns nobody any more.
    pub(super) fn forget_ringing(&mut self, agent: &str) {
        if let Some(asked) = self.ringing.remove(agent).and_then(|r| r.asked) {
            let _ = asked.send(Reply::Error("the bell was changed meanwhile".into()));
        }
    }
}

impl Daemon {
    pub(super) fn save_rings(&self) {
        let written = serde_json::to_vec(&self.bells.records).map_err(|e| e.to_string());
        let path = self.home.rings();
        let written = written.and_then(|b| write_private(&path, &b).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log::error!("saving rings.json: {e}");
        }
    }

    /// The events that wait for `agent` and that it has not seen.
    pub(super) fn waits_for(&self, agent: &str, now: u64) -> BTreeSet<u64> {
        let record = self.bells.records.get(agent);
        let seen = |c: u64| record.is_some_and(|r| r.has_seen(c));
        cursors(waiting(&self.pad, agent, now).filter(|e| !seen(e.cursor)))
    }

    /// Rings for every agent that is due, after [`Self::wake_pad`] handed out what it could.
    pub(super) fn ring_who_waits(&mut self, now: u64) {
        let newest = self.pad.next_cursor;
        let first = self.pad.events.first().map_or(newest + 1, |e| e.cursor);
        let agents = self.bells.bells.keys();
        let agents = agents.filter(|a| !self.bells.is_ringing(a));
        for agent in agents.cloned().collect::<Vec<String>>() {
            let waits = self.waits_for(&agent, now);
            let listening = self.somebody_waits_as(&agent, now);
            let record = self.bells.records.entry(agent.clone()).or_default();
            record.keep(first, newest);
            if record.is_due(&waits, listening, now) {
                self.ring(&agent, &waits, now, None);
            }
        }
    }

    fn somebody_waits_as(&self, agent: &str, now: u64) -> bool {
        let live = self.pad_waiters.iter().filter(|w| !w.reply.is_closed());
        let mut names = live.filter_map(|w| self.waits_as(w, now));
        names.any(|n| n.as_str() == agent)
    }

    pub(super) fn ring(
        &mut self,
        agent: &str,
        waits: &BTreeSet<u64>,
        now: u64,
        asked: Option<oneshot::Sender<Reply>>,
    ) {
        let Some(bell) = self.bells.bells.get(agent).cloned() else {
            return;
        };
        let record = self.bells.records.entry(agent.to_owned()).or_default();
        record.begins(waits, now);
        self.save_rings();
        log::info!("ringing for {agent}: {} waiting", waits.len());
        self.bells.last_id += 1;
        let id = self.bells.last_id;
        let request = self.bells.door.ring(bell, body(agent, waits.len()));
        let (agent, done) = (agent.to_owned(), self.bells.done.clone());
        self.bells
            .ringing
            .insert(agent.clone(), Ringing { id, asked });
        tokio::spawn(async move {
            let rang = request.await;
            // A daemon that was signed out meanwhile no longer asks.
            let _ = done.send(Rung { agent, id, rang });
        });
    }

    pub(super) fn on_rung(&mut self, rung: Rung) {
        let Rung { agent, id, rang } = rung;
        if self.bells.ringing.get(&agent).is_none_or(|r| r.id != id) {
            return;
        }
        let asked = self.bells.ringing.remove(&agent).and_then(|r| r.asked);
        if let Some(record) = self.bells.records.get_mut(&agent) {
            record.ended(rang);
        }
        self.save_rings();
        let said = rang.words();
        if rang == Rang::Started {
            log::info!("rang for {agent}: {said}");
        } else {
            log::warn!("rang for {agent}: {said}");
        }
        if let Some(asked) = asked {
            let _ = asked.send(match rang {
                Rang::Started => Reply::Ok(json!({ "agent": agent, "result": said })),
                _ => Reply::Error(format!("{agent} was not started: {said}")),
            });
        }
    }

    /// A waiter named `name` was handed the event `cursor`.
    pub(super) fn took(&mut self, name: Option<&AgentName>, cursor: u64, now: u64) {
        let record = name.and_then(|n| self.bells.records.get_mut(n.as_str()));
        if record.is_some_and(|r| r.was_shown(&BTreeSet::from([cursor]), None, now)) {
            self.save_rings();
        }
    }

    /// An agent looked at what waits for it: it need not be told of that by a ring.
    pub(super) fn looked(&mut self, who: Option<&AgentName>, at: Looked) {
        let now = super::now_ms();
        let Some(name) = who.map(AgentName::as_str) else {
            return;
        };
        let Some(record) = self.bells.records.get_mut(name) else {
            return;
        };
        let events = waiting(&self.pad, name, now).filter(|e| at.shows(e.kind));
        let (stay, over): (Vec<_>, Vec<_>) = events.partition(|e| stays(e.kind));
        let shown = cursors(stay.iter().chain(&over).copied());
        if record.was_shown(&shown, over.iter().map(|e| e.cursor), now) {
            self.save_rings();
        }
    }

    /// How this Device wakes `agent`, if it can.
    pub(super) fn rings(&self, agent: &str) -> Option<String> {
        self.bells.bells.get(agent)?;
        let last = self.bells.records.get(agent).and_then(Record::last);
        let refused = last
            .and_then(|l| l.rang)
            .filter(|r| matches!(r, Rang::Refused(_)));
        Some(match refused {
            None => format!("This device wakes {agent} by its web address, within a minute or so."),
            Some(r) => format!(
                "This device wakes {agent} by its web address, but the last try failed ({}). `sw-mcp wake test {agent}` tries again.",
                r.words()
            ),
        })
    }

    /// How a note left for `agent` on this Device reaches it.
    pub(super) fn reaches(&self, agent: &str) -> String {
        let listens = self.listens(agent).0;
        if listens == Listens::AtOnce {
            return format!("{agent} runs on this device now and is shown the note.");
        }
        let how = match listens {
            Listens::WhenItLooks => {
                format!(
                    "{agent} runs on this device but is not listening: it sees the note when it looks."
                )
            }
            _ => format!(
                "No {agent} is listening on this device: the note waits until one looks, at most until expires_at."
            ),
        };
        let woken = self.rings(agent).unwrap_or_else(|| {
            format!("Nothing here wakes it. If it can be started by a web request, give this device the address: `sw-mcp wake set {agent} --url <address>`.")
        });
        format!("{how} {woken}")
    }
}
