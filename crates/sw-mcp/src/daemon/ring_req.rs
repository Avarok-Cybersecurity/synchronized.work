//! What a terminal asks about bells. No answer holds a key, or more of an address than its host.

use serde_json::{Value, json};
use sw_protocol::agent::AgentName;
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use super::{Daemon, now_ms};
use crate::bell::Bell;
use crate::bell::record::{APART_MS, PER_HOUR, Record};
use crate::bell::secret::Secret;
use crate::hand::when::utc;
use crate::home::write_private;
use crate::ipc::{Reply, WakeRequest};

impl Daemon {
    pub(super) fn wake_request(&mut self, request: WakeRequest, reply: oneshot::Sender<Reply>) {
        let answer = match request {
            WakeRequest::Test { agent } => match self.may_test(&agent) {
                Ok(()) => {
                    let now = now_ms();
                    let waits = self.waits_for(&agent, now);
                    return self.ring(&agent, &waits, now, Some(reply));
                }
                Err(e) => Err(e),
            },
            WakeRequest::Set {
                agent,
                url,
                key,
                replace,
            } => self.set_bell(&agent, &url, &key, replace),
            WakeRequest::List => Ok(self.bell_list()),
            WakeRequest::Remove { agent } => self.remove_bell(&agent),
        };
        let _ = reply.send(match answer {
            Ok(v) => Reply::Ok(v),
            Err(e) => Reply::Error(e),
        });
    }

    fn save_bells(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec(&self.bells.bells).map_err(|e| e.to_string())?;
        write_private(&self.home.bells(), &Zeroizing::new(bytes)).map_err(|e| e.to_string())
    }

    fn set_bell(
        &mut self,
        agent: &str,
        url: &Secret,
        key: &Secret,
        replace: bool,
    ) -> Result<Value, String> {
        let agent = agent.parse::<AgentName>()?.to_string();
        let bell = Bell::new(url, key)?;
        if let Some(old) = self.bells.bells.get(&agent)
            && !replace
        {
            return Err(format!(
                "{agent} is already woken at {}; add --replace to change that",
                old.address.host()
            ));
        }
        let host = bell.address.host().to_owned();
        let old = self.bells.bells.insert(agent.clone(), bell);
        if let Err(e) = self.save_bells() {
            match old {
                Some(old) => self.bells.bells.insert(agent, old),
                None => self.bells.bells.remove(&agent),
            };
            return Err(e);
        }
        self.bells.forget_ringing(&agent);
        self.bells.records.entry(agent.clone()).or_default().anew();
        self.save_rings();
        log::info!("{agent} is woken at {host} from now on");
        Ok(
            json!({ "agent": agent, "host": host, "replaced": old.is_some(),
            "next": format!("sw-mcp wake test {agent}") }),
        )
    }

    fn remove_bell(&mut self, agent: &str) -> Result<Value, String> {
        let old = self.bells.bells.remove(agent);
        let old = old.ok_or_else(|| no_bell(agent))?;
        if let Err(e) = self.save_bells() {
            self.bells.bells.insert(agent.to_owned(), old);
            return Err(e);
        }
        self.bells.forget_ringing(agent);
        self.bells.records.remove(agent);
        self.save_rings();
        log::info!("{agent} is not woken any more");
        Ok(json!({ "agent": agent, "removed": true }))
    }

    fn bell_list(&self) -> Value {
        let now = now_ms();
        let shown = |(agent, bell): (&String, &Bell)| {
            let last = self.bells.records.get(agent).and_then(Record::last);
            let result = last.map(|l| match l.rang {
                Some(r) => r.words(),
                None if self.bells.is_ringing(agent) => "on its way".into(),
                None => "not known: the daemon stopped before the answer".into(),
            });
            json!({ "agent": agent, "host": bell.address.host(),
                "waiting": self.waits_for(agent, now).len(),
                "last_ring": last.map(|l| utc(l.at_ms)), "last_result": result })
        };
        json!({ "wakes": self.bells.bells.iter().map(shown).collect::<Vec<_>>() })
    }

    /// A test is a request like any other, so the limits hold for it too.
    fn may_test(&self, agent: &str) -> Result<(), String> {
        if !self.bells.bells.contains_key(agent) {
            return Err(no_bell(agent));
        }
        if self.bells.is_ringing(agent) {
            return Err(format!(
                "a ring for {agent} is on its way; see `sw-mcp wake list`"
            ));
        }
        let record = self.bells.records.get(agent);
        if record.is_none_or(|r| r.may_call(now_ms())) {
            return Ok(());
        }
        Err(format!(
            "{agent} was rung a moment ago; at most one ring in {} s and {PER_HOUR} in an hour. See `sw-mcp wake list`",
            APART_MS / 1000
        ))
    }
}

fn no_bell(agent: &str) -> String {
    // What was asked for can be anything; only a name is repeated.
    let named = agent.parse::<AgentName>().map(|a| a.to_string());
    let named = named.unwrap_or_else(|_| "that agent".into());
    format!("{named} has no address to be woken at; `sw-mcp wake list` shows those that have one")
}
