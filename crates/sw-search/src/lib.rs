//! Finds a Task by its words. The Tasks become a LatticeDB: a node each with
//! [`sw_model::embedding`]'s vector of its title, and an edge from each Task to those in it.
//!
//! The database lives in memory and is made again when the Tasks change: the fold it comes from
//! is the record, so there is nothing to migrate, no copy of other people's titles on a disk,
//! and no second writer to keep out.

use std::collections::BTreeMap;
use std::future::Future;

use citadel_app_data::fs::{KvFs, MemKv};
use citadel_app_data::lattice::core::LatticeResult;
use citadel_app_data::lattice::{Db, Distance, Hit, Node, Queries, Schema, key};
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use sw_model::embedding::{DIMS, embed, tokens};
use sw_model::search::{Entry, Found, shares_a_word};

/// A Task's place is followed this far up and down: deeper than any tree people make, and an
/// end to one whose parents go round in a circle.
const DEPTH: usize = 32;
/// Candidates compared per answer wanted, since the nearest may share no word.
const CANDIDATES: usize = 4;

#[derive(Debug, Serialize, Deserialize)]
struct Row {
    task: String,
}

struct Index {
    db: Db<KvFs<MemKv>>,
    tasks: BTreeMap<String, Entry>,
}

/// The index of the Tasks last asked about.
#[derive(Default)]
pub struct TaskSearch {
    index: Option<Index>,
}

impl std::fmt::Debug for TaskSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let tasks = self.index.as_ref().map(|i| i.tasks.len());
        f.debug_struct("TaskSearch").field("tasks", &tasks).finish()
    }
}

impl TaskSearch {
    pub fn new() -> Self {
        Self::default()
    }

    /// The `limit` of `tasks` most like `question`, nearest first; with `within`, only Tasks in
    /// that one, at any depth.
    pub fn find(
        &mut self,
        tasks: Vec<Entry>,
        question: &str,
        within: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Found>, String> {
        let tasks: BTreeMap<_, _> = tasks.into_iter().map(|t| (t.id.clone(), t)).collect();
        if tokens(question).is_empty() || tasks.is_empty() {
            return Ok(Vec::new());
        }
        let index = match self.index.take().filter(|i| i.tasks == tasks) {
            Some(same) => same,
            None => Index::of(tasks)?,
        };
        let found = index.find(question, within, limit);
        self.index = Some(index);
        found
    }
}

/// Memory answers at once, so nothing here ever waits.
fn at_once<T, E: std::fmt::Display>(work: impl Future<Output = Result<T, E>>) -> Result<T, String> {
    let done = work.now_or_never().ok_or("the task index had to wait")?;
    done.map_err(|e| format!("the task index: {e}"))
}

impl Index {
    fn of(tasks: BTreeMap<String, Entry>) -> Result<Self, String> {
        let schema = Schema::new().vectors(DIMS, Distance::Cosine);
        let folder = KvFs::new(MemKv::default());
        let mut db = at_once(Db::open(&folder, "tasks", schema))?;
        let node = |t: &Entry| -> LatticeResult<Node> {
            let row = Row { task: t.id.clone() };
            let node = Node::new(key(&t.id), "Task", &row)?;
            Ok(node.vector(embed(&t.title, "").to_vec()))
        };
        // A title without a word has no vector and nothing to find it by.
        let named = tasks.values().filter(|t| !tokens(&t.title).is_empty());
        let nodes: LatticeResult<Vec<Node>> = named.map(node).collect();
        at_once(async { db.add_all(nodes?).await })?;
        for t in tasks.values() {
            let known = |id: &str| tasks.get(id).is_some_and(|t| !tokens(&t.title).is_empty());
            if let Some(parent) = t.parent.as_deref()
                && known(parent)
                && known(&t.id)
            {
                at_once(db.connect(key(parent), key(&t.id), "HAS"))?;
            }
        }
        Ok(Self { db, tasks })
    }

    fn find(
        &self,
        question: &str,
        within: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Found>, String> {
        let like = embed(question, "").to_vec();
        let candidates = limit.saturating_mul(CANDIDATES);
        let near: LatticeResult<Vec<Hit<Row>>> = match within {
            Some(id) if !self.tasks.contains_key(id) => return Err(format!("no task {id}")),
            Some(id) => self.db.nearest_linked(key(id), DEPTH, like, candidates),
            None => self.db.nearest(like, candidates),
        };
        Ok(near
            .map_err(|e| format!("the task index: {e}"))?
            .iter()
            .filter_map(|hit| self.tasks.get(&hit.value.task))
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
