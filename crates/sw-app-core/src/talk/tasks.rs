//! The open tasks of the project this page is linked to, beside the conversation, with what each
//! agent on one last said. The whole tree is the project's board.

use citadel_app_sdk_types::calls::conversation::{
    CONVERSATION_MAX_ENTRIES, ConversationAside, ConversationItem,
};
use sw_client::live::{ProjectState, TaskView};
use sw_model::Status;

use super::faces::line;
use crate::graph::project_name;

/// Agents named on one task; more are counted.
const AGENTS: usize = 3;
const HIDDEN: &str = "Title hidden by the owner";

pub fn aside(state: &ProjectState) -> ConversationAside {
    // The project is a task itself, and is named above.
    let open: Vec<&TaskView> = state
        .tasks
        .values()
        .filter(|t| t.id != state.project_id && !closed(t))
        .collect();
    let items = open.iter().take(CONVERSATION_MAX_ENTRIES);
    let count = match open.len() {
        0 => String::new(),
        n => format!(": {n}"),
    };
    ConversationAside {
        heading: line(&format!("Tasks in {}{count}", project_name(state))),
        items: items.map(|t| item(state, t)).collect(),
        empty: "No open task.".into(),
    }
}

fn closed(t: &TaskView) -> bool {
    matches!(t.status, Some(Status::Done | Status::Cancelled))
}

fn item(state: &ProjectState, task: &TaskView) -> ConversationItem {
    let on_it: Vec<_> = state
        .agents
        .values()
        .filter(|a| a.task_id == task.id)
        .collect();
    let mut lines: Vec<String> = on_it
        .iter()
        .take(AGENTS)
        .map(|a| match &a.last_line {
            Some(said) => line(&format!("{}: {said}", a.id)),
            None => line(&a.id),
        })
        .collect();
    if on_it.len() > AGENTS {
        lines.push(format!("and {} more", on_it.len() - AGENTS));
    }
    ConversationItem {
        title: line(task.title.as_deref().unwrap_or(HIDDEN)),
        lines,
    }
}
