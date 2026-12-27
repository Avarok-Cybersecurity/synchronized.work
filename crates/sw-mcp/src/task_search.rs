//! `task_search`: the tasks of a project this Device sees, found by their words and place. The
//! titles are other people's, so they are answered as every such text is: marked untrusted,
//! without terminal control sequences, and bounded.

use serde_json::{Value, json};
use sw_model::search::Entry;
use sw_search::TaskSearch;

use crate::frame::{MAX_ITEMS, sanitize};
use crate::status::ProjectView;

pub fn answer(
    project: &ProjectView,
    question: &str,
    within: Option<&str>,
    limit: usize,
) -> Result<Value, String> {
    let entry = |(id, t): (&String, &crate::status::TaskView)| {
        Some(Entry {
            id: id.clone(),
            title: t.title.clone()?,
            parent: t.parent.clone(),
        })
    };
    let entries = project.tasks.iter().filter_map(entry).collect();
    let found = TaskSearch::new().find(entries, question, within, limit.min(MAX_ITEMS))?;
    let tasks: Vec<Value> = found
        .into_iter()
        .map(|f| {
            let on_it = project.agents.iter().filter(|(_, a)| a.task_id == f.id);
            let agents: Vec<Value> = on_it
                .map(|(id, a)| json!({ "agent_id": id, "lane": a.lane }))
                .collect();
            let path: Vec<String> = f.path.iter().map(|t| sanitize(t)).collect();
            json!({
                "task_id": f.id,
                "title": sanitize(&f.title),
                "in": path,
                "status": project.tasks.get(&f.id).and_then(|t| t.status.as_ref()),
                "agents": agents,
            })
        })
        .collect();
    Ok(json!({ "untrusted": true, "tasks": tasks }))
}
