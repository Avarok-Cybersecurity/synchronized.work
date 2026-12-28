#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Progress lines: the node keeps an Agent's last one, sends it to those who may see it, and
//! forgets it with the Task.

mod feed_support;
mod support;

use feed_support::*;
use support::*;
use sw_client::live::ProjectState;
use sw_model::{EndpointKind, Lane, Visibility};
use sw_node::core::NodeRefusal;
use sw_protocol::body::Audience;
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;

fn device(w: &mut World, who: Who, p: Payload) -> Result<Sent, NodeRefusal> {
    w.send_as(who, EndpointKind::Device, Audience::Node, p)
}

fn status(agent: &str, task: &str, lane: Lane) -> Payload {
    Payload::StatusUpdate(StatusUpdate {
        agent_id: agent.into(),
        task_id: task.into(),
        lane,
        blockers: vec![],
        harness: "sw-mcp".into(),
    })
}

fn line(agent: &str, bodies: &[&str]) -> Payload {
    let item = |b: &&str| ProgressItem {
        at: NOW,
        kind: "progress".into(),
        body: (*b).into(),
    };
    Payload::ProgressEvent(ProgressEvent {
        agent_id: agent.into(),
        events: bodies.iter().map(item).collect(),
    })
}

fn seen(w: &mut World, cid: u64) -> ProjectState {
    let mut state = ProjectState::new("p");
    for bytes in subscribe(w, cid, "p", 0).unwrap().iter().map(|(_, b)| b) {
        state.fold(&SwMessage::from_bytes(bytes).unwrap()).unwrap();
    }
    state
}

fn last(state: &ProjectState, agent: &str) -> Option<String> {
    state.agents.get(agent).and_then(|a| a.last_line.clone())
}

#[test]
fn a_line_reaches_followers_now_and_whoever_comes_later_and_a_restart_keeps_it() {
    let mut w = with_member();
    let member = w.bob.controller.cid;
    subscribe(&mut w, member, "p", 0).unwrap();
    device(&mut w, Who::Alice, status("box", "p", Lane::Running)).unwrap();
    let sent = device(
        &mut w,
        Who::Alice,
        line("box", &["1 of 7 done", "2 of 7 done"]),
    )
    .unwrap();
    let live = events(&sent, member);
    assert_eq!(live.len(), 1);
    assert_eq!(
        (live[0].body.typ, live[0].kind.as_str()),
        (3, "progress_event")
    );
    assert_eq!(
        last(&seen(&mut w, member), "box").as_deref(),
        Some("2 of 7 done")
    );
    // The state is reported again after the line: who comes later still reads both.
    device(&mut w, Who::Alice, status("box", "p", Lane::Waiting)).unwrap();
    let state = seen(&mut w, member);
    assert_eq!(last(&state, "box").as_deref(), Some("2 of 7 done"));
    assert_eq!(state.agents["box"].lane, Lane::Waiting);
    w.node = restarted(&w);
    w.connect(member);
    assert_eq!(
        last(&seen(&mut w, member), "box").as_deref(),
        Some("2 of 7 done")
    );
}

#[test]
fn a_task_only_its_owner_reads_hides_its_lines_from_members() {
    let mut w = with_member();
    alice(&mut w, create("s", Some("p"), Visibility::Owner));
    device(&mut w, Who::Alice, status("box", "s", Lane::Running)).unwrap();
    device(&mut w, Who::Alice, line("box", &["secret"])).unwrap();
    let (owner, member) = (w.alice.controller.cid, w.bob.controller.cid);
    assert_eq!(last(&seen(&mut w, owner), "box").as_deref(), Some("secret"));
    let state = seen(&mut w, member);
    assert!(
        state.agents.contains_key("box"),
        "control: the agent is shown"
    );
    assert_eq!(last(&state, "box"), None);
}

#[test]
fn deleting_the_task_deletes_the_agent_and_its_line_from_the_store() {
    let mut w = with_member();
    alice(&mut w, create("s", Some("p"), Visibility::Members));
    device(&mut w, Who::Alice, status("box", "s", Lane::Running)).unwrap();
    device(&mut w, Who::Alice, line("box", &["2 of 7 done"])).unwrap();
    let stored = |w: &World| {
        let holds = |v: &Vec<u8>| v.windows(11).any(|s| s == b"2 of 7 done");
        w.stored.values().filter(|v| holds(v)).count()
    };
    assert_eq!(stored(&w), 1);
    let gone = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Delete,
        task_id: "s".into(),
        fields: TaskFields::EMPTY,
    });
    alice(&mut w, gone);
    assert_eq!(stored(&w), 0);
    let member = w.bob.controller.cid;
    let state = seen(&mut w, member);
    assert!(!state.tasks.contains_key("s") && !state.agents.contains_key("box"));
    assert_eq!(
        device(&mut w, Who::Alice, line("box", &["more"])),
        Err(NodeRefusal::NoSuchAgent)
    );
}

#[test]
fn only_the_device_that_reported_the_agent_speaks_for_it_and_not_without_end() {
    let mut w = with_member();
    device(&mut w, Who::Alice, status("box", "p", Lane::Running)).unwrap();
    assert_eq!(
        device(&mut w, Who::Bob, line("box", &["not mine"])),
        Err(NodeRefusal::NoSuchAgent)
    );
    let bobs = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Create,
        task_id: "b".into(),
        fields: TaskFields {
            title: Some("b".into()),
            parent: Some("p".into()),
            visibility: Some(Visibility::Members),
            ..TaskFields::EMPTY
        },
    });
    device(&mut w, Who::Bob, bobs).unwrap();
    assert_eq!(
        device(&mut w, Who::Bob, status("box", "b", Lane::Running)),
        Err(NodeRefusal::TakenByAnotherPerson),
        "nor takes its name"
    );
    // The test rules allow four lines a minute.
    for _ in 0..4 {
        device(&mut w, Who::Alice, line("box", &["x"])).unwrap();
    }
    assert!(matches!(
        device(&mut w, Who::Alice, line("box", &["x"])),
        Err(NodeRefusal::CapReached(_))
    ));
}
