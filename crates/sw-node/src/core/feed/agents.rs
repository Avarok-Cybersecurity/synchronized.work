//! What Devices report of their Agents: the state each is in, and its last progress line.

use sw_model::{Cid, IdFp};
use sw_protocol::payload::{ProgressEvent, StatusUpdate};

use super::{AgentMark, Author, Entry, agent_mark_key, agent_to_bytes};
use crate::core::{Effect, NodeCore, NodeRefusal};

impl NodeCore {
    /// Whether `iss` may report `s`: viewers know an Agent of a project by its name, so no one
    /// else's may take it.
    pub(in crate::core) fn agent_is_free(
        &self,
        iss: &IdFp,
        s: &StatusUpdate,
    ) -> Result<(), NodeRefusal> {
        let project = self.tree.get(&s.task_id).map(|t| t.project.as_str());
        let mark = project.and_then(|p| self.feed.agent(p, &s.agent_id));
        match mark {
            Some(m) if m.by.iss != *iss => Err(NodeRefusal::TakenByAnotherPerson),
            _ => Ok(()),
        }
    }

    /// Marks and sends an Agent's new `STATUS_UPDATE`. Its last line, if it has one, moves
    /// behind it, so that a viewer who catches up reads them in this order.
    pub(in crate::core) fn feed_status(
        &mut self,
        by: Author,
        s: &StatusUpdate,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let Some(task) = self.tree.get(&s.task_id) else {
            return Ok(Vec::new());
        };
        let project = task.project.clone();
        let mut effects = self.adopt_unmarked(&project, &[])?;
        let cursor = self.feed.next_cursor(&project);
        let before = self.feed.agent(&project, &s.agent_id);
        // A line about another Task is not this one's.
        let same = before.filter(|m| m.status.task_id == s.task_id);
        let line = same.and_then(|m| m.last.clone());
        let mark = AgentMark {
            project,
            cursor,
            by,
            status: s.clone(),
            last: line.map(|(_, item)| (cursor + 1, item)),
        };
        effects.push(self.put_agent_mark(mark.clone())?);
        effects.extend(self.fan_out(&mark.project, Entry::Agent(&mark))?);
        Ok(effects)
    }

    /// An Agent's progress: the last line of the batch is kept and sent, for an Agent this
    /// Device reported the state of before.
    pub(in crate::core) fn progress(
        &mut self,
        cid: Cid,
        by: Author,
        p: &ProgressEvent,
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let known = self.feed.agent_of(&p.agent_id, cid);
        let known = known.filter(|m| m.by.iss == by.iss);
        let Some(mut mark) = known.cloned() else {
            return Err(NodeRefusal::NoSuchAgent);
        };
        // Whoever left the project, or whose Task is gone, reports nothing more there.
        let task = self.tree.get(&mark.status.task_id);
        if !task.is_some_and(|t| t.may_work(&by.iss)) {
            return Err(NodeRefusal::NotAWorker);
        }
        let Some(line) = p.events.last() else {
            return Err(NodeRefusal::Malformed);
        };
        let rate = self.rules.limits.progress_rate_per_min;
        if !self.progress_rate.take(&by.iss, now_ms, rate) {
            return Err(NodeRefusal::CapReached("progress lines per minute"));
        }
        let cursor = self.feed.next_cursor(&mark.project);
        mark.last = Some((cursor, line.clone()));
        let put = self.put_agent_mark(mark.clone())?;
        let mut effects = vec![put];
        let entry = Entry::Progress(&mark, cursor, line);
        effects.extend(self.fan_out(&mark.project, entry)?);
        Ok(effects)
    }

    fn put_agent_mark(&mut self, mark: AgentMark) -> Result<Effect, NodeRefusal> {
        let put = Effect::Put {
            key: agent_mark_key(&mark.project, &mark.status.agent_id),
            value: agent_to_bytes(&mark)?,
        };
        self.feed.put_agent(mark);
        Ok(put)
    }
}
