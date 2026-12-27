//! Finds a Task by its words. The Tasks become a LatticeDB: a node each with
//! [`sw_model::embedding`]'s vector of its title, and an edge from each Task to those in it.
//!
//! The database lives in memory and is made again when the Tasks change: the fold it comes from
//! is the record, so there is nothing to migrate, no copy of other people's titles on a disk,
//! and no second writer to keep out.

use std::collections::{BTreeMap, BTreeSet};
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
/// Tasks read, or edges made, in one step. A host stops an app that computes for seconds on
/// end, and this many take tens of milliseconds even when thousands are there.
pub const STEP: usize = 32;

#[derive(Debug, Serialize, Deserialize)]
struct Row {
    task: String,
}

struct Index {
    db: Db<KvFs<MemKv>>,
    tasks: BTreeMap<String, Entry>,
    /// Tasks whose edge from the one they are in is still to be made.
    unlinked: BTreeSet<String>,
}

/// What a [`TaskSearch::step`] found.
#[derive(Debug)]
pub struct Answer {
    pub found: Vec<Found>,
    /// Some Tasks were not read yet: another step reads on, and may find more.
    pub more: bool,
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
        let tasks = by_id(tasks);
        if tokens(question).is_empty() || tasks.is_empty() {
            return Ok(Vec::new());
        }
        while self.read(&tasks)? {}
        self.nearest(question, within, limit)
    }

    /// [`find`](Self::find) in bounded work: reads at most [`STEP`] more of `tasks` and answers
    /// from those read so far.
    pub fn step(
        &mut self,
        tasks: Vec<Entry>,
        question: &str,
        limit: usize,
    ) -> Result<Answer, String> {
        let tasks = by_id(tasks);
        if tokens(question).is_empty() || tasks.is_empty() {
            return Ok(Answer {
                found: Vec::new(),
                more: false,
            });
        }
        let more = self.read(&tasks)?;
        let found = self.nearest(question, None, limit)?;
        Ok(Answer { found, more })
    }

    fn nearest(
        &self,
        question: &str,
        within: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Found>, String> {
        match &self.index {
            Some(index) => index.find(question, within, limit),
            None => Ok(Vec::new()),
        }
    }

    /// Reads one step of `tasks`; whether any are left. One that was renamed, moved or removed
    /// starts the index over. An index that failed is not kept.
    fn read(&mut self, tasks: &BTreeMap<String, Entry>) -> Result<bool, String> {
        let kept = self.index.take().filter(|i| i.is_part_of(tasks));
        let mut index = match kept {
            Some(index) => index,
            None => Index::empty()?,
        };
        let more = index.read(tasks)?;
        self.index = Some(index);
        Ok(more)
    }
}

/// Memory answers at once, so nothing here ever waits.
fn at_once<T, E: std::fmt::Display>(work: impl Future<Output = Result<T, E>>) -> Result<T, String> {
    let done = work.now_or_never().ok_or("the task index had to wait")?;
    done.map_err(|e| format!("the task index: {e}"))
}

fn by_id(tasks: Vec<Entry>) -> BTreeMap<String, Entry> {
    tasks.into_iter().map(|t| (t.id.clone(), t)).collect()
}

/// A title without a word has no vector and nothing to find it by.
fn named(task: &Entry) -> bool {
    !tokens(&task.title).is_empty()
}

impl Index {
    fn empty() -> Result<Self, String> {
        let schema = Schema::new().vectors(DIMS, Distance::Cosine);
        let folder = KvFs::new(MemKv::default());
        Ok(Self {
            db: at_once(Db::open(&folder, "tasks", schema))?,
            tasks: BTreeMap::new(),
            unlinked: BTreeSet::new(),
        })
    }

    fn is_part_of(&self, tasks: &BTreeMap<String, Entry>) -> bool {
        self.tasks.iter().all(|(id, t)| tasks.get(id) == Some(t))
    }

    /// The nodes first, then the edges between them.
    fn read(&mut self, tasks: &BTreeMap<String, Entry>) -> Result<bool, String> {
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
        let node = |t: &Entry| -> LatticeResult<Node> {
            let row = Row { task: t.id.clone() };
            let node = Node::new(key(&t.id), "Task", &row)?;
            Ok(node.vector(embed(&t.title, "").to_vec()))
        };
        let nodes: LatticeResult<Vec<Node>> = new.iter().filter(|t| named(t)).map(node).collect();
        at_once(async { self.db.add_all(nodes?).await })?;
        // Those in a Task that only came now, and the new ones themselves.
        let ids: BTreeSet<&str> = new.iter().map(|t| t.id.as_str()).collect();
        let waited = |t: &&Entry| t.parent.as_deref().is_some_and(|p| ids.contains(p));
        let waited = self.tasks.values().filter(waited).map(|t| t.id.clone());
        self.unlinked.extend(waited);
        self.unlinked.extend(new.iter().map(|t| t.id.clone()));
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
