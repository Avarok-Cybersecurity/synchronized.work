//! What one agent on this Device works on.

use std::collections::BTreeMap;

use sw_model::work::{Work, work_limits};

use crate::frame::sanitize_bounded;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mine {
    pub work: Work,
    pub since: u64,
    pub until: u64,
}

impl Mine {
    /// Adds what a hand-off holds for the same agent, as far as an announcement goes.
    fn join(&mut self, held: &Self) {
        let own = std::mem::take(&mut self.work.files);
        let held_files = &held.work.files;
        let more = own.into_iter().filter(|f| !held_files.contains(f));
        self.work.files = held_files.iter().cloned().chain(more).collect();
        self.work.files.truncate(work_limits::FILES);
        let both = format!("{} · {}", held.work.summary, self.work.summary);
        self.work.summary = sanitize_bounded(&both, work_limits::SUMMARY_BYTES);
        self.until = self.until.max(held.until);
    }
}

/// What the agents announced and what hand-offs hold for them, one for each agent and
/// repository.
pub(super) fn joined<'a>(announced: impl Iterator<Item = &'a Mine>, held: &'a [Mine]) -> Vec<Mine> {
    let mut all: BTreeMap<(String, String), Mine> = BTreeMap::new();
    for m in announced.chain(held) {
        all.entry((m.work.agent.clone(), m.work.repo.clone()))
            .and_modify(|one| one.join(m))
            .or_insert_with(|| m.clone());
    }
    all.into_values().collect()
}
