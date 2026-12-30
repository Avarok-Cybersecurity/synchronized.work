//! The Tasks as a LatticeDB in memory: a node each with its title's vector, and an edge from
//! each Task to those in it.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use citadel_app_data::fs::{KvFs, MemKv};
use citadel_app_data::lattice::core::LatticeResult;
use citadel_app_data::lattice::{Db, Distance, Node, Queries, Schema, key};
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use sw_model::embedding::{DIMS, cosine, embed, tokens};
use sw_model::search::{Entry, Found, shares_a_word};

use super::{STEP, by_id};

/// A Task's place is followed this far up and down: deeper than any tree people make, and an
/// end to one whose parents go round in a circle.
const DEPTH: usize = 32;
/// Candidates compared per answer wanted, since the nearest may share no word.
const CANDIDATES: usize = 4;

#[derive(Debug, Serialize, Deserialize)]
struct Row {
    task: String,
}

pub(super) struct Index {
    db: Db<KvFs<MemKv>>,
    pub tasks: BTreeMap<String, Entry>,
    /// Each named Task's vector, as the database holds it.
    vectors: BTreeMap<String, [f32; DIMS]>,
    /// Tasks whose edge from the one they are in is still to be made.
    unlinked: BTreeSet<String>,
}

/// Memory answers at once, so nothing here ever waits.
fn at_once<T, E: std::fmt::Display>(work: impl Future<Output = Result<T, E>>) -> Result<T, String> {
    let done = work.now_or_never().ok_or("the task index had to wait")?;
    done.map_err(|e| format!("the task index: {e}"))
}

/// A title without a word has no vector and nothing to find it by.
fn named(task: &Entry) -> bool {
    !tokens(&task.title).is_empty()
}

impl Index {
    pub fn empty() -> Result<Self, String> {
        let schema = Schema::new().vectors(DIMS, Distance::Cosine);
        let folder = KvFs::new(MemKv::default());
        Ok(Self {
            db: at_once(Db::open(&folder, "tasks", schema))?,
            tasks: BTreeMap::new(),
            vectors: BTreeMap::new(),
            unlinked: BTreeSet::new(),
        })
    }

    pub fn is_part_of(&self, tasks: &BTreeMap<String, Entry>) -> bool {
        self.tasks.iter().all(|(id, t)| tasks.get(id) == Some(t))
    }

    /// The nodes first, then the edges between them.
    pub fn read(&mut self, tasks: &BTreeMap<String, Entry>) -> Result<bool, String> {
        let unread = tasks.iter().filter(|(id, _)| !self.tasks.contains_key(*id));
        let new: Vec<Entry> = unread.take(STEP).map(|(_, t)| t.clone()).collect();
        if new.is_empty() {
            self.link()?;
        } else {
            self.add(new)?;
        }
        Ok(self.tasks.len() < tasks.len() || !self.unlinked.is_empty())
    }

    fn add(&mut self, new: Vec<Entry>) -> Result<(), String> {
        let vectors = new.iter().filter(|t| named(t));
        let vectors: Vec<(&Entry, [f32; DIMS])> =
            vectors.map(|t| (t, embed(&t.title, ""))).collect();
        let node = |(t, vector): &(&Entry, [f32; DIMS])| -> LatticeResult<Node> {
            let row = Row { task: t.id.clone() };
            Ok(Node::new(key(&t.id), "Task", &row)?.vector(vector.to_vec()))
        };
        let nodes: LatticeResult<Vec<Node>> = vectors.iter().map(node).collect();
        at_once(async { self.db.add_all(nodes?).await })?;
        // Those in a Task that only came now, and the new ones themselves.
        let ids: BTreeSet<&str> = new.iter().map(|t| t.id.as_str()).collect();
        let waited = |t: &&Entry| t.parent.as_deref().is_some_and(|p| ids.contains(p));
        let waited = self.tasks.values().filter(waited).map(|t| t.id.clone());
        self.unlinked.extend(waited);
        self.unlinked.extend(new.iter().map(|t| t.id.clone()));
        let vectors = vectors.into_iter().map(|(t, v)| (t.id.clone(), v));
        let vectors: Vec<(String, [f32; DIMS])> = vectors.collect();
        self.vectors.extend(vectors);
        self.tasks.extend(by_id(new));
        Ok(())
    }

    fn link(&mut self) -> Result<(), String> {
        for _ in 0..STEP {
            let Some(id) = self.unlinked.pop_first() else {
                break;
            };
            let known = |id: &str| self.tasks.get(id).filter(|t| named(t));
            let parent = known(&id).and_then(|t| known(t.parent.as_deref()?));
            if let Some(parent) = parent {
                let from = key(&parent.id);
                at_once(self.db.connect(from, key(&id), "HAS"))?;
            }
        }
        Ok(())
    }

    pub fn find(
        &self,
        question: &str,
        within: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Found>, String> {
        let like = embed(question, "");
        // Every Task is compared when none is named to look in: the database's index over all
        // of them is approximate, and passed over the nearest of a few hundred near-alike titles.
        let near: Vec<&String> = match within {
            Some(id) if !self.tasks.contains_key(id) => return Err(format!("no task {id}")),
            Some(id) => {
                let candidates = limit.saturating_mul(CANDIDATES);
                let near =
                    (self.db).nearest_linked::<Row>(key(id), DEPTH, like.to_vec(), candidates);
                let near = near.map_err(|e| format!("the task index: {e}"))?;
                let known = |task: &String| self.tasks.get_key_value(task).map(|(id, _)| id);
                near.iter()
                    .filter_map(|hit| known(&hit.value.task))
                    .collect()
            }
            None => {
                let mut all: Vec<(f32, &String)> =
                    (self.vectors.iter().map(|(id, v)| (cosine(&like, v), id))).collect();
                all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
                all.into_iter().map(|(_, id)| id).collect()
            }
        };
        Ok(near
            .into_iter()
            .filter_map(|id| self.tasks.get(id))
            .filter(|t| shares_a_word(question, &t.title))
            .take(limit)
            .map(|t| Found {
                id: t.id.clone(),
                title: t.title.clone(),
                path: self.path(t),
            })
            .collect())
    }

    fn path(&self, task: &Entry) -> Vec<String> {
        let up = |t: &&Entry| self.tasks.get(t.parent.as_deref()?);
        let mut path: Vec<String> = std::iter::successors(up(&task), up)
            .take_while(|t| t.id != task.id)
            .take(DEPTH)
            .map(|t| t.title.clone())
            .collect();
        path.reverse();
        path
    }
}
