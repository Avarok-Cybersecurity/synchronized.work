#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `task_search` over the daemon's fold: tasks as the node's events state them, found by their
//! words and by the task they are in, with the agents on them.

use ciborium::value::Value;
use sw_mcp::status::Projection;
use sw_mcp::task_search::answer;
use sw_model::IdFp;
use sw_protocol::payload::{Event, EventBody};
use sw_protocol::wire::Raw;

fn t(s: &str) -> Value {
    Value::Text(s.into())
}

fn map(pairs: &[(&str, Value)]) -> Value {
    Value::Map(pairs.iter().map(|(k, v)| (t(k), v.clone())).collect())
}

fn event(cursor: u64, typ: u8, payload: Value) -> Event {
    Event {
        project_id: "p1".into(),
        cursor,
        kind: "test".into(),
        body: EventBody {
            typ,
            from: 53249,
            iss: IdFp::parse("3foriftckvpoy2rh").unwrap(),
            payload: Raw(payload),
        },
    }
}

fn task(cursor: u64, id: &str, title: &str, parent: Option<&str>) -> Event {
    let mut fields = vec![("title", t(title))];
    fields.extend(parent.map(|p| ("parent", t(p))));
    let write = [
        ("op", t("create")),
        ("task_id", t(id)),
        ("fields", map(&fields)),
    ];
    event(cursor, 10, map(&write))
}

fn project() -> Projection {
    let mut seen = Projection::empty();
    seen.apply_event(task(1, "p1", "Spring release", None));
    seen.apply_event(task(2, "docs", "Write the docs", Some("p1")));
    seen.apply_event(task(
        3,
        "guide",
        "Windows \u{1b}[31minstall guide",
        Some("docs"),
    ));
    seen.apply_event(task(4, "setup", "Windows installer", Some("p1")));
    let status = [
        ("agent_id", t("agent-1")),
        ("task_id", t("guide")),
        ("lane", t("running")),
        ("blockers", Value::Array(vec![])),
        ("harness", t("claude-code")),
    ];
    seen.apply_event(event(5, 2, map(&status)));
    seen
}

#[test]
fn a_task_is_found_with_its_place_and_the_agents_on_it() {
    let seen = project();
    let said = answer(seen.project("p1").unwrap(), "install guide", None, 5).unwrap();
    assert_eq!(said["untrusted"], true);
    let first = &said["tasks"][0];
    assert_eq!(first["task_id"], "guide");
    assert_eq!(
        first["title"], "Windows install guide",
        "no terminal sequence"
    );
    assert_eq!(
        first["in"],
        serde_json::json!(["Spring release", "Write the docs"])
    );
    assert_eq!(first["agents"][0]["agent_id"], "agent-1");
}

#[test]
fn within_a_task_leaves_the_others_out_and_a_removed_task_is_not_found() {
    let mut seen = project();
    let ids = |seen: &Projection, within| {
        let said = answer(seen.project("p1").unwrap(), "windows", within, 5).unwrap();
        let tasks = said["tasks"].as_array().unwrap().clone();
        let mut ids: Vec<String> = tasks
            .iter()
            .map(|t| t["task_id"].as_str().unwrap().into())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(&seen, None), ["guide", "setup"]);
    assert_eq!(ids(&seen, Some("docs")), ["guide"]);
    let gone = map(&[
        ("op", t("delete")),
        ("task_id", t("setup")),
        ("fields", map(&[])),
    ]);
    seen.apply_event(event(6, 10, gone));
    assert_eq!(ids(&seen, None), ["guide"]);
}
