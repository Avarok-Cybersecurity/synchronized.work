#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The linked project's open tasks, as the conversation lists them beside it.

mod support;

use citadel_app_sdk_types::calls::conversation::ConversationLine;
use support::*;
use sw_app_core::{CanvasAbi, Input, talk};

#[test]
fn a_shown_checkout_says_when_it_was_active_as_an_instant() {
    let mut app = app(granted(true, true), CanvasAbi::Cw5);
    connected(&mut app, Some(linked_to("p")));
    let line = agent_with_line("p", 3, "t1", "4 of 7 done (57%) · last active 23:55 UTC");
    let events = [task("p", 1, "p", "p"), task("p", 2, "t1", "The parser")];
    for body in events.into_iter().chain(line) {
        app.handle(Input::SessionMessage { body });
    }
    let mut state = app.live().unwrap().state().clone();
    // 2026-12-28 00:01 UTC: the report crossed midnight.
    let written = 1_798_416_060_000;
    state.agents.get_mut("agent-1").unwrap().last_line_ms = Some(written);
    let aside = talk::tasks(&state);
    assert_eq!(aside.heading, "Tasks in the linked project: 1");
    let active = ConversationLine {
        text: "last active".into(),
        at_ms: Some(written - 6 * 60_000),
    };
    let said = [ConversationLine::from("agent-1: 4 of 7 done (57%)"), active];
    assert_eq!(aside.items[0].lines, said);

    let agent = state.agents.get_mut("agent-1").unwrap();
    agent.last_line = Some("last active 29:99 UTC".into());
    let lines = talk::tasks(&state).items.remove(0).lines;
    assert_eq!(lines, ["agent-1: last active 29:99 UTC".into()]);
}

#[test]
fn the_open_tasks_of_the_project_are_listed_with_what_their_agents_said() {
    let mut app = app(granted(true, true), CanvasAbi::Cw5);
    connected(&mut app, Some(linked_to("p")));
    let line = agent_with_line("p", 3, "t1", "half of the tests pass");
    let events = [
        task("p", 1, "p", "Relay"),
        task("p", 2, "t1", "Fix the relay"),
    ];
    for body in events.into_iter().chain(line) {
        app.handle(Input::SessionMessage { body });
    }
    let aside = talk::tasks(app.live().unwrap().state());
    assert_eq!(aside.heading, "Tasks in Relay: 1");
    let [item] = aside.items.as_slice() else {
        panic!("one open task: {aside:?}")
    };
    assert_eq!(item.title, "Fix the relay");
    assert_eq!(item.lines, ["agent-1: half of the tests pass".into()]);

    let mut state = app.live().unwrap().state().clone();
    let done = state.tasks.get_mut("t1").unwrap();
    done.status = Some(sw_model::Status::Done);
    let aside = talk::tasks(&state);
    assert_eq!(
        (aside.heading.as_str(), aside.items.len()),
        ("Tasks in Relay", 0)
    );
}
