#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The linked project's open tasks, as the conversation lists them beside it.

mod support;

use support::*;
use sw_app_core::{CanvasAbi, Input, talk};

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
    assert_eq!(item.lines, ["agent-1: half of the tests pass"]);

    let mut state = app.live().unwrap().state().clone();
    let done = state.tasks.get_mut("t1").unwrap();
    done.status = Some(sw_model::Status::Done);
    let aside = talk::tasks(&state);
    assert_eq!(
        (aside.heading.as_str(), aside.items.len()),
        ("Tasks in Relay", 0)
    );
}
