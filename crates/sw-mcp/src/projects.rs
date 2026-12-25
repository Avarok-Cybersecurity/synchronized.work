//! The projects this Device knows (pure): those its Person created, and those it asked to join
//! by invite, with the name the invite carried. Only the daemon reads and writes
//! `projects.json`; the node stays the authority on who is a member.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sw_model::membership::Decisions;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Created here; this Person owns it.
    Owner,
    /// An invite was spent; the owner's answer decides.
    Requested,
    /// The node lists this Person as a member.
    Member,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    pub name: String,
    pub role: Role,
    /// The owner's `id_fp`.
    pub owner: String,
    pub at: u64,
    /// The repositories whose work announcements the members of this project may read
    /// (`sw-mcp project link`). None unless this Device's user chose them.
    #[serde(default)]
    pub repos: BTreeSet<String>,
    /// The Device of this Person's own (`kid`) that said who the owner is. Absent when this
    /// Device knows it first-hand: it created the project, or read the invite.
    #[serde(default)]
    pub owner_from: Option<String>,
    /// Who is in it, as the owner's Devices (`kid`) signed.
    #[serde(default, with = "stored")]
    pub decisions: Said,
    /// When each of those was signed.
    #[serde(default)]
    pub signed_at: BTreeMap<String, u64>,
    /// What other people signed while they were taken for the owner; it still holds if they are.
    #[serde(default)]
    pub others: BTreeMap<String, Kept>,
    /// This Device's own statement has not come back from the node, and is sent again until then.
    #[serde(default)]
    pub list_due: bool,
    /// Whom that statement lets in for the first time.
    #[serde(default)]
    pub new_in: BTreeSet<String>,
    /// The node has had a statement of this Device's.
    #[serde(default)]
    pub at_node: bool,
    /// Whom each of this Person's other Devices put out, for the user's eyes.
    #[serde(default)]
    pub put_out: BTreeMap<String, BTreeSet<String>>,
}

pub type Said = Decisions<String, String>;

/// Whether the Device `kid` of the Person `id_fp` was signed out: `(id_fp, kid)`.
pub type Gone<'a> = &'a dyn Fn(&str, &str) -> bool;

/// What one owner's Devices signed, and when each did: how old this Device's view may be.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    #[serde(with = "stored")]
    pub decisions: Said,
    pub signed_at: BTreeMap<String, u64>,
}

/// [`Said`] in `projects.json`.
mod stored {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use sw_model::membership::{Decisions, Stand, Statement};

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct One {
        seq: u64,
        people: BTreeMap<String, Of>,
    }

    /// A `Stand`.
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Of {
        read: Option<BTreeMap<String, u64>>,
        out_at: u64,
    }

    pub fn serialize<S: Serializer>(d: &super::Said, to: S) -> Result<S::Ok, S::Error> {
        let of = |s: &Stand<String>| Of {
            read: s.read.clone(),
            out_at: s.out_at,
        };
        let one = |s: &Statement<String, String>| One {
            seq: s.seq,
            people: s.people.iter().map(|(p, s)| (p.clone(), of(s))).collect(),
        };
        let all: BTreeMap<&String, One> = d.by.iter().map(|(k, s)| (k, one(s))).collect();
        all.serialize(to)
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(from: D) -> Result<super::Said, D::Error> {
        let all = BTreeMap::<String, One>::deserialize(from)?;
        let stand = |o: Of| Stand {
            read: o.read,
            out_at: o.out_at,
        };
        let one = |o: One| Statement {
            seq: o.seq,
            people: o.people.into_iter().map(|(p, o)| (p, stand(o))).collect(),
        };
        let by = all.into_iter().map(|(k, o)| (k, one(o))).collect();
        Ok(Decisions { by })
    }
}

impl Known {
    pub fn new(name: String, role: Role, owner: String, at: u64) -> Self {
        Self {
            name,
            role,
            owner,
            at,
            repos: BTreeSet::new(),
            owner_from: None,
            decisions: Decisions::default(),
            signed_at: BTreeMap::new(),
            others: BTreeMap::new(),
            list_due: false,
            new_in: BTreeSet::new(),
            at_node: false,
            put_out: BTreeMap::new(),
        }
    }

    /// The owner has signed who is in the project.
    pub fn is_listed(&self) -> bool {
        !self.decisions.by.is_empty()
    }

    /// The owner, unless only a Device `me` signed out since had named them.
    pub fn owner_known(&self, me: &str, gone: Gone<'_>) -> Option<&str> {
        let from = self.owner_from.as_deref();
        let known = !self.owner.is_empty() && from.is_none_or(|kid| !gone(me, kid));
        known.then_some(self.owner.as_str())
    }

    /// `from`: the Device of this Person's own that said so; `None` if this one knows it itself.
    /// What was decided stays with the owner who decided it.
    pub fn name_owner(&mut self, owner: &str, from: Option<String>) {
        if self.owner != owner {
            let next = self.others.remove(owner).unwrap_or_default();
            let last = Kept {
                decisions: std::mem::replace(&mut self.decisions, next.decisions),
                signed_at: std::mem::replace(&mut self.signed_at, next.signed_at),
            };
            let last_owner = std::mem::replace(&mut self.owner, owner.to_owned());
            if !last.decisions.by.is_empty() {
                self.others.insert(last_owner, last);
            }
            self.list_due = false;
            self.new_in.clear();
            self.at_node = self.is_listed();
        }
        self.owner_from = from;
    }

    /// Whom the owner let in.
    pub fn let_in(&self, gone: Gone<'_>) -> BTreeSet<String> {
        self.decisions.members(&|kid| gone(&self.owner, kid))
    }

    /// Whom `me` may seal this project's text to: oneself, the owner, and, if `me` is one of
    /// them, those the owner let in.
    pub fn trusted(&self, me: &str, gone: Gone<'_>) -> BTreeSet<String> {
        let mut out = BTreeSet::from([me.to_owned()]);
        if let Some(owner) = self.owner_known(me, gone) {
            out.insert(owner.to_owned());
            let let_in = self.let_in(gone);
            if owner == me || let_in.contains(me) {
                out.extend(let_in);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projects {
    pub projects: BTreeMap<String, Known>,
}

impl Projects {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|e| format!("projects.json: {e}"))
    }

    pub fn to_json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|e| format!("projects.json: {e}"))
    }

    /// Records a project; an owned project is never downgraded to a request. `false` if it is
    /// known under another owner, who is not in doubt (`owner_known`).
    pub fn record(&mut self, id: &str, known: Known, me: &str, gone: Gone<'_>) -> bool {
        let Some(before) = self.projects.get_mut(id) else {
            self.projects.insert(id.to_owned(), known);
            return true;
        };
        let held = before.owner_known(me, gone);
        if held.is_some_and(|owner| owner != known.owner) {
            return false;
        }
        if before.role != Role::Owner || held.is_none() {
            before.role = known.role;
            before.name = known.name;
            before.at = known.at;
        }
        before.name_owner(&known.owner, None);
        true
    }

    /// Whether the members of `id` may read announcements about `repo`.
    pub fn links(&self, id: &str, repo: &str) -> bool {
        self.projects
            .get(id)
            .is_some_and(|k| k.repos.contains(repo))
    }

    /// Starts or stops sharing announcements about `repo` with the members of `id`.
    pub fn link(&mut self, id: &str, known: impl FnOnce() -> Known, repo: &str, on: bool) {
        let entry = self.projects.entry(id.to_owned()).or_insert_with(known);
        if on {
            entry.repos.insert(repo.to_owned());
        } else {
            entry.repos.remove(repo);
        }
    }

    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.projects.get(id).map(|k| k.name.as_str())
    }
}
