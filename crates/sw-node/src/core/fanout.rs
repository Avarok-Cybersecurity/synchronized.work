//! What one applied change sends and stores: the Tasks it wrote, the viewers' `EVENT`s
//! (`feed`) and the significant events' `NOTIFY`s (design §4.6, §4.7).

use std::collections::BTreeMap;

use sw_model::IdFp;
use sw_protocol::payload::JoinAnswer;

use super::dispatch::task_key;
use super::feed::Author;
use super::tree::Change;
use super::{Effect, NodeCore, NodeRefusal, codec};

impl NodeCore {
    /// An owner's answer. The people it admits hear which Devices of the project were signed
    /// out, and everyone of it gets the new directory.
    pub(super) fn join_answer(
        &mut self,
        iss: &IdFp,
        a: &JoinAnswer,
        by: &Author,
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let mut asked = self.tree.tasks.values();
        let project = asked
            .find(|t| t.requests.contains_key(&a.request_id))
            .map(|t| t.project.clone());
        let was = project.as_deref().and_then(|p| self.tree.members(p));
        let was = was.unwrap_or_default();
        let change = self.tree.join_answer(iss, a, now_ms)?;
        let mut effects = self.apply_change(change, by, now_ms)?;
        if a.accept {
            if let Some(project) = &project {
                let is = self.tree.members(project).unwrap_or_default();
                for person in is.difference(&was) {
                    effects.extend(self.tell_sign_outs(person, project));
                }
            }
            effects.extend(self.push_directories(project.as_slice())?);
        }
        Ok(effects)
    }

    pub(super) fn apply_change(
        &mut self,
        change: Change,
        by: &Author,
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let mut effects = Vec::new();
        for id in &change.stored {
            if let Some(task) = self.tree.get(id) {
                effects.push(Effect::Put {
                    key: task_key(id),
                    value: codec::task_to_bytes(task)?,
                });
            }
        }
        for id in &change.deleted {
            effects.push(Effect::Delete { key: task_key(id) });
        }
        effects.extend(self.feed_change(&change, by)?);
        for event in &change.events {
            let Some(task) = self.tree.get(&event.task) else {
                continue;
            };
            let live: BTreeMap<_, _> = event
                .recipients
                .iter()
                .map(|p| (p.clone(), self.viewing_sessions(p, &task.project)))
                .collect();
            let sessions = |p: &sw_model::IdFp| live.get(p).cloned().unwrap_or_default();
            for (to, bytes) in self.notifier.fan_out(event, task, &sessions, now_ms)? {
                effects.push(Effect::Send { to, bytes });
            }
        }
        Ok(effects)
    }
}
