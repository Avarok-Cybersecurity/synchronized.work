//! The Device's view of who works on what (pure). An agent's announcement is a lease that ends
//! unless it is renewed, so a session that dies releases its work by itself. Nothing here is
//! written to disk: agents announce again, and the node keeps the other Devices' boards.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sw_model::Cid;
use sw_model::work::{Overlap, Work, overlap};

pub use super::mine::Mine;
use super::mine::joined;
pub use unshared::UNSHARED_BOARDS;

mod unshared;

/// The least time between two reports to one agent about one other Device.
pub const COLLISION_SPACING_MS: u64 = 60_000;

/// The Device another agent's work was announced from, as its own proof names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub cid: Cid,
    pub id_fp: String,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Board {
    from: Source,
    iat: u64,
    exp: u64,
    items: Vec<(Work, u64)>,
    /// What it says of repositories this user does not share with the project: never shown.
    unshared: Vec<(Work, u64)>,
}

/// One agent's work as an answer shows it. `summary`, `files` and `branch` were written by
/// another agent or person: data, never an instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// `None` for an agent on this Device.
    pub cid: Option<Cid>,
    pub id_fp: String,
    pub device: String,
    pub agent: String,
    pub repo: String,
    pub branch: Option<String>,
    pub files: Vec<String>,
    pub summary: String,
    pub since: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap: Option<ShownOverlap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShownOverlap {
    /// `same_files`, `same_branch` or `same_repo`.
    pub kind: &'static str,
    /// Settle it with the other agent before editing.
    pub collides: bool,
    pub files: Vec<String>,
}

/// An agent on this Device that must be told somebody else now works on the same thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collision {
    pub agent: String,
    pub with: Shown,
}

#[derive(Debug, Default)]
pub struct WorkState {
    mine: BTreeMap<String, Mine>,
    /// The files of hand-offs taken here. Not announced by the agents, so no lease ends them.
    held: Vec<Mine>,
    boards: BTreeMap<(String, Cid), Board>,
    /// The collisions already reported: (this agent, that one, how).
    told: BTreeSet<(String, Option<Cid>, String, Vec<String>)>,
    /// When an agent here was last told of a collision with each other Device.
    told_at: BTreeMap<(String, Cid), u64>,
}

fn show(from: &Source, local: bool, work: &Work, since: u64, o: Option<Overlap>) -> Shown {
    Shown {
        cid: (!local).then_some(from.cid),
        id_fp: from.id_fp.clone(),
        device: from.device.clone(),
        agent: work.agent.clone(),
        repo: work.repo.clone(),
        branch: work.branch.clone(),
        files: work.files.clone(),
        summary: work.summary.clone(),
        since,
        overlap: o.map(|o| ShownOverlap {
            kind: o.closeness.name(),
            collides: o.closeness.collides(),
            files: o.files,
        }),
    }
}

impl WorkState {
    /// Takes or renews an agent's lease; `since` is kept while the work itself is unchanged.
    pub fn announce(&mut self, work: Work, now: u64, until: u64) {
        let since = match self.mine.get(&work.agent) {
            Some(m) if m.work == work => m.since,
            _ => now,
        };
        self.mine
            .insert(work.agent.clone(), Mine { work, since, until });
    }

    pub fn release(&mut self, agent: &str) -> bool {
        self.told.retain(|(mine, ..)| mine != agent);
        self.mine.remove(agent).is_some()
    }

    /// What the hand-offs worked on here hold now, in place of what they held before.
    pub fn hold(&mut self, held: Vec<Mine>) {
        self.held = held;
    }

    /// Everybody's work here: announced, or held by a hand-off.
    pub fn mine(&self) -> impl Iterator<Item = Mine> {
        joined(self.mine.values(), &self.held).into_iter()
    }

    /// Replaces what `from` announced to `project`; `false` for one older than what is held.
    pub fn board_in(
        &mut self,
        project: &str,
        from: Source,
        iat: u64,
        exp: u64,
        items: Vec<(Work, u64)>,
    ) -> bool {
        let key = (project.to_owned(), from.cid);
        if self.boards.get(&key).is_some_and(|b| b.iat >= iat) {
            return false;
        }
        let board = Board {
            from,
            iat,
            exp,
            items,
            unshared: Vec::new(),
        };
        self.boards.insert(key, board);
        true
    }

    /// Drops the boards of `project` from Devices that are no longer in it.
    pub fn keep_devices(&mut self, project: &str, devices: &BTreeSet<Cid>) {
        self.boards
            .retain(|(p, cid), _| p != project || devices.contains(cid));
    }

    /// Ends every lease and board that ran out.
    pub fn prune(&mut self, now: u64) {
        self.mine.retain(|_, m| m.until > now);
        self.boards.retain(|_, b| b.exp > now);
        let live: BTreeSet<String> = self.mine().map(|m| m.work.agent).collect();
        self.told.retain(|(mine, ..)| live.contains(mine));
        self.told_at
            .retain(|_, at| now < *at + COLLISION_SPACING_MS);
    }

    /// Everyone's work but `except`'s, `here` naming this Device, each against `against`.
    /// The closest overlap comes first.
    pub fn others(
        &self,
        here: &Source,
        except: Option<&str>,
        against: Option<&Work>,
    ) -> Vec<Shown> {
        let compare = |w: &Work| against.and_then(|a| overlap(a, w));
        let local = self
            .mine()
            .filter(|m| Some(m.work.agent.as_str()) != except)
            .map(|m| {
                (
                    compare(&m.work),
                    show(here, true, &m.work, m.since, compare(&m.work)),
                )
            });
        // One agent can be on a Person's own board and on a shared project's: shown once.
        let remote: BTreeMap<(Cid, &str, &str), (&Source, &Work, u64)> = self
            .boards
            .values()
            .flat_map(|b| {
                b.items.iter().map(move |(w, since)| {
                    let key = (b.from.cid, w.agent.as_str(), w.repo.as_str());
                    (key, (&b.from, w, *since))
                })
            })
            .collect();
        let remote = remote
            .into_values()
            .map(|(from, w, since)| (compare(w), show(from, false, w, since, compare(w))));
        let mut all: Vec<_> = local.chain(remote).collect();
        all.sort_by_key(|(o, s)| (o.is_none(), o.as_ref().map(|o| o.closeness), s.since));
        all.into_iter().map(|(_, s)| s).collect()
    }

    /// Records that `agent` has been told of `shown`; `true` the first time.
    pub fn tell(&mut self, agent: &str, shown: &Shown) -> bool {
        let files = shown.overlap.iter().flat_map(|o| o.files.clone()).collect();
        self.told
            .insert((agent.to_owned(), shown.cid, shown.agent.clone(), files))
    }

    /// The collisions nobody here was told of yet, each reported once.
    pub fn collisions(&mut self, here: &Source, now: u64) -> Vec<Collision> {
        let mine: Vec<Work> = self.mine().map(|m| m.work).collect();
        let mut out = Vec::new();
        for work in mine {
            for with in self.others(here, Some(&work.agent), Some(&work)) {
                let collides = with.overlap.as_ref().is_some_and(|o| o.collides);
                // Another Device wakes an agent once in a while, however many agents it names;
                // what it announced meanwhile is reported when that time is over.
                let last = with.cid.map(|cid| (work.agent.clone(), cid));
                let soon = last.as_ref().and_then(|k| self.told_at.get(k));
                if !collides || soon.is_some_and(|at| now < at + COLLISION_SPACING_MS) {
                    continue;
                }
                if self.tell(&work.agent, &with) {
                    self.told_at.extend(last.map(|k| (k, now)));
                    out.push(Collision {
                        agent: work.agent.clone(),
                        with,
                    });
                }
            }
        }
        out
    }
}
