//! The open tasks of the project this page is linked to, beside the conversation, with what each
//! agent on one last said. The whole tree is the project's board.

use citadel_app_sdk_types::calls::conversation::{
    CONVERSATION_MAX_ENTRIES, ConversationAside, ConversationItem, ConversationLine,
};
use sw_client::live::{AgentView, ProjectState, TaskView};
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
    let name = match project_name(state) {
        // `sw-mcp project create` gives the node the id in place of the name.
        id if id == state.project_id => "the linked project".into(),
        name => name,
    };
    let count = match open.len() {
        0 => String::new(),
        n => format!(": {n}"),
    };
    ConversationAside {
        heading: line(&format!("Tasks in {name}{count}")),
        items: items.map(|t| item(state, t)).collect(),
        empty: "No open task.".into(),
    }
}

fn closed(t: &TaskView) -> bool {
    matches!(t.status, Some(Status::Done | Status::Cancelled))
}

const DAY_MS: u64 = 86_400_000;

/// The instant "last active 09:45 UTC" names, as `sw-mcp` ends a shown checkout's report; the
/// last such time before the report was written.
fn active(part: &str, written_ms: u64) -> Option<u64> {
    let clock = part.strip_prefix("last active ")?.strip_suffix(" UTC")?;
    let (h, m) = clock.split_once(':')?;
    let (h, m): (u64, u64) = (h.parse().ok()?, m.parse().ok()?);
    let of_day = (h < 24 && m < 60).then_some((h * 60 + m) * 60_000)?;
    let since = (written_ms % DAY_MS + DAY_MS - of_day) % DAY_MS;
    written_ms.checked_sub(since)
}

/// An agent and its last words; a time in them is left for the page to write.
fn said(a: &AgentView) -> Vec<ConversationLine> {
    let Some(words) = &a.last_line else {
        return vec![line(&a.id).into()];
    };
    let written = a.last_line_ms.unwrap_or_default();
    let mut at = None;
    let kept: Vec<&str> = words
        .split(" · ")
        .filter(|part| match active(part, written) {
            Some(ms) => at.replace(ms).is_some(),
            None => true,
        })
        .collect();
    let Some(at) = at else {
        return vec![line(&format!("{}: {words}", a.id)).into()];
    };
    let first = match kept.join(" · ") {
        rest if rest.is_empty() => a.id.clone(),
        rest => format!("{}: {rest}", a.id),
    };
    vec![line(&first).into(), super::words::when("last active", at)]
}

fn item(state: &ProjectState, task: &TaskView) -> ConversationItem {
    let on_it: Vec<_> = state
        .agents
        .values()
        .filter(|a| a.task_id == task.id)
        .collect();
    let mut lines: Vec<ConversationLine> =
        on_it.iter().take(AGENTS).flat_map(|a| said(a)).collect();
    if on_it.len() > AGENTS {
        lines.push(format!("and {} more", on_it.len() - AGENTS).into());
    }
    ConversationItem {
        title: line(task.title.as_deref().unwrap_or(HIDDEN)),
        lines,
        bot: None,
    }
}
