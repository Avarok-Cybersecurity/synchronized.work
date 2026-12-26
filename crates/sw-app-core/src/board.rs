//! The points this app draws: `sw-view`'s, without the levels that say nothing new. The Task
//! that is the project itself is the project's box; a person is drawn only where they are not
//! the project's owner, who is named once in that box; and an Agent and its last line are one
//! point, the session, so what a session is and how far it got are read together.

use sw_client::live::ProjectState;
use sw_view::points::{lane_name, points};
use sw_view::{Kind, Point, ViewNode};

use crate::copy;
use crate::graph::project_name;

/// Characters of an identity's fingerprint that tell people apart at a glance.
const SHORT_ID: usize = 8;

/// The node sends viewers no display names, so the owner is named by role and short id.
fn project_detail(state: &ProjectState, tasks: usize) -> String {
    let owner = state.tasks.get(&state.project_id);
    let owner = owner
        .and_then(|t| t.owner.as_ref())
        .map(ToString::to_string);
    let count = format!("{tasks} {}", if tasks == 1 { "task" } else { "tasks" });
    match owner {
        Some(id) => {
            let short: String = id.chars().take(SHORT_ID).collect();
            format!("{count} · {} {short}", copy::OWNER)
        }
        None => count,
    }
}

fn session(state: &ProjectState, point: Point) -> Point {
    let agent = state.agents.get(&point.label);
    let line = agent.and_then(|a| a.last_line.clone());
    let lane = agent.map(|a| lane_name(a.lane).to_owned());
    Point {
        kind: Kind::Progress,
        detail: line.unwrap_or_else(|| copy::NO_PROGRESS.to_owned()),
        state: lane,
        ..point
    }
}

pub fn board(state: &ProjectState) -> Vec<Point> {
    let root = format!("task:{}", state.project_id);
    let owner = state.tasks.get(&state.project_id);
    let owner = owner.and_then(|t| t.owner.as_ref());
    let owner = owner.map(|o| format!("/person:{o}"));
    let mut out: Vec<Point> = Vec::new();
    // Where each of `sw-view`'s points went; one left out is where its parent is.
    let mut at: Vec<usize> = Vec::new();
    for p in points(state, &project_name(state)) {
        let parent = p.parent.map(|i| at[i]);
        let repeats = match p.kind {
            Kind::Task => p.id == root,
            Kind::Person => owner.as_ref().is_some_and(|o| p.id.ends_with(o)),
            Kind::Progress => true,
            Kind::Project | Kind::Agent => false,
        };
        if let (true, Some(above)) = (repeats, parent) {
            at.push(above);
            continue;
        }
        at.push(out.len());
        let p = Point { parent, ..p };
        out.push(match p.kind {
            Kind::Agent => session(state, p),
            _ => p,
        });
    }
    let tasks = out.iter().filter(|p| p.kind == Kind::Task).count();
    if let Some(project) = out.first_mut() {
        project.detail = project_detail(state, tasks);
    }
    out
}

/// What a point is called where only one text can be given: a screen reader, a hit region.
pub fn spoken(kind: Kind, label: &str, detail: &str, state: Option<&str>) -> String {
    match (kind, state) {
        (Kind::Progress, Some(lane)) => format!("{label}, {lane}: {detail}"),
        _ => label.to_owned(),
    }
}

pub fn spoken_node(n: &ViewNode) -> String {
    spoken(n.kind, &n.label, &n.detail, n.state.as_deref())
}

/// [`spoken`] for every point of the board, in draw order.
pub fn names(state: &ProjectState) -> Vec<String> {
    let name = |p: &Point| spoken(p.kind, &p.label, &p.detail, p.state.as_deref());
    board(state).iter().map(name).collect()
}

/// A session's own line: what it is called and what it is doing.
pub fn heading(node: &ViewNode) -> String {
    match (node.kind, &node.state) {
        (Kind::Progress, Some(lane)) => format!("{} · {lane}", node.label),
        _ => node.label.clone(),
    }
}
