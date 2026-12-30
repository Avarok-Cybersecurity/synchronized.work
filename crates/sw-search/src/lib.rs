//! Finds a Task by its words. The Tasks become a LatticeDB: a node each with
//! [`sw_model::embedding`]'s vector of its title, and an edge from each Task to those in it.
//!
//! The database lives in memory and is made again when the Tasks change: the fold it comes from
//! is the record, so there is nothing to migrate, no copy of other people's titles on a disk,
//! and no second writer to keep out.

mod index;

use std::collections::BTreeMap;

use sw_model::embedding::tokens;
use sw_model::search::{Entry, Found};

use index::Index;

/// Tasks read, or edges made, in one step. A host stops an app that computes for seconds on
/// end, and this many take tens of milliseconds even when thousands are there.
pub const STEP: usize = 32;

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

fn by_id(tasks: Vec<Entry>) -> BTreeMap<String, Entry> {
    tasks.into_iter().map(|t| (t.id.clone(), t)).collect()
}
