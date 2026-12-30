//! The agents running on this Device and the names they go by, so that two of one name can be
//! told apart. A session holds its name for a while and renews it as long as it runs.

use std::collections::{BTreeMap, BTreeSet};

use sw_protocol::agent::AgentName;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    name: AgentName,
    until_ms: u64,
}

/// Session id to the name it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Here(BTreeMap<String, Held>);

impl Here {
    /// Gives the session `id` a name, or renews the one it holds. `had` is the one it held at a
    /// daemon that has since restarted; otherwise it is `wanted`, numbered if that is taken.
    pub fn hold(
        &mut self,
        id: &str,
        wanted: &AgentName,
        had: Option<&AgentName>,
        now_ms: u64,
        lease_ms: u64,
    ) -> AgentName {
        self.0.retain(|_, h| h.until_ms > now_ms);
        let taken: BTreeSet<&AgentName> = self.0.values().map(|h| &h.name).collect();
        let held = self.0.get(id).map(|h| h.name.clone());
        let again = || had.filter(|n| !taken.contains(n)).cloned();
        // One of the first `taken + 1` numbers is free.
        let numbered = || {
            (1..=taken.len() + 1)
                .map(|n| wanted.numbered(n))
                .find(|n| !taken.contains(n))
        };
        let name = held.or_else(again).or_else(numbered);
        let name = name.unwrap_or_else(|| wanted.clone());
        let held = Held {
            name: name.clone(),
            until_ms: now_ms + lease_ms,
        };
        self.0.insert(id.to_owned(), held);
        name
    }

    pub fn name_of(&self, id: &str, now_ms: u64) -> Option<AgentName> {
        let held = self.0.get(id).filter(|h| h.until_ms > now_ms);
        held.map(|h| h.name.clone())
    }

    /// The session that goes by `name`.
    pub fn id_of(&self, name: &str, now_ms: u64) -> Option<&String> {
        let mut live = self.0.iter().filter(|(_, h)| h.until_ms > now_ms);
        live.find(|(_, h)| h.name.as_str() == name)
            .map(|(id, _)| id)
    }

    pub fn leave(&mut self, id: &str) {
        self.0.remove(id);
    }

    pub fn names(&self, now_ms: u64) -> BTreeSet<String> {
        let live = self.0.values().filter(|h| h.until_ms > now_ms);
        live.map(|h| h.name.to_string()).collect()
    }
}
