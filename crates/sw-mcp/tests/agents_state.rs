#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Several agents on one device, in the state alone: their names, whom an event wakes, and
//! what a note says about who wrote it.

mod support;

use std::collections::BTreeSet;

use support::pad_made::*;
use sw_mcp::pad::event::{Trust, render};
use sw_mcp::pad::here::Here;
use sw_mcp::pad::state::*;
use sw_mcp::pad::wake::Waiting;
use sw_protocol::agent::AgentName;

fn name(n: &str) -> AgentName {
    n.parse().unwrap()
}

fn next_named(s: &mut PadState, name: Option<&str>, here: &[&str]) -> Option<EventRec> {
    let here: BTreeSet<String> = here.iter().map(|n| (*n).to_owned()).collect();
    s.next_for(0, Waiting { agent: None, name }, &here)
}

#[test]
fn two_of_one_name_are_numbered_and_a_name_comes_back() {
    let mut here = Here::default();
    let claude = name("claude");
    let mut hold = |id, had: Option<&str>, now| {
        let had = had.map(name);
        here.hold(id, &claude, had.as_ref(), now, 100).to_string()
    };
    assert_eq!(hold("a", None, 0), "claude");
    assert_eq!(hold("b", None, 0), "claude-2");
    assert_eq!(hold("a", None, 50), "claude", "renewed, not numbered again");
    assert_eq!(hold("b", None, 50), "claude-2");
    assert_eq!(hold("a", Some("claude-2"), 60), "claude", "held by b");
    assert_eq!(hold("c", None, 155), "claude-2", "b is gone, a is not");
    let mut here = Here::default();
    let had = name("claude-2");
    let back = here.hold("b", &claude, Some(&had), 0, 100);
    assert_eq!(back, had.clone(), "after the daemon restarted");
    assert_eq!(here.hold("a", &claude, Some(&had), 0, 100), claude);
    assert_eq!(here.names(50).len(), 2);
    assert_eq!(here.name_of("b", 50), Some(had));
    assert_eq!(here.name_of("b", 100), None);
    here.leave("b");
    assert_eq!(here.names(50).into_iter().collect::<Vec<_>>(), ["claude"]);
    assert!(here.names(100).is_empty(), "at the end of the lease");
}

#[test]
fn a_note_for_one_agent_waits_for_that_one() {
    let mut s = PadState::default();
    let mut n = note("alice", "for codex", NOW);
    n.for_agents = vec!["codex".into()];
    s.note_in("a", n, LIMITS).unwrap();
    for other in [Some("claude"), Some("codex-2"), None] {
        assert_eq!(next_named(&mut s, other, &[]), None, "{other:?}");
    }
    let event = next_named(&mut s, Some("codex"), &[]).unwrap();
    let shown = render(&s, &event, "bob").unwrap();
    let line = "\nfor: the agent \"codex\" on this device, nobody else\n";
    assert!(shown.frame.contains(line), "{}", shown.frame);
    s.note_in("b", note("alice", "for all", NOW), LIMITS)
        .unwrap();
    assert_eq!(next_named(&mut s, None, &[]).unwrap().note_id, "b");
    let event = next(&mut s, 0).unwrap();
    let shown = render(&s, &event, "bob").unwrap();
    assert!(!shown.frame.contains("\nfor: "), "control");
}

#[test]
fn an_answer_goes_to_the_agent_that_asked_and_you_hear_of_it() {
    let world = || {
        let mut s = PadState::default();
        let mut mine = sent(&["bob"]);
        mine.agent = Some("claude".into());
        s.sent.insert("n".into(), mine);
        let mut a = ack("bob");
        a.agent = Some("codex".into());
        s.ack_in("k", "n", a, NOW + 1).unwrap();
        s
    };
    let mut s = world();
    assert_eq!(next_named(&mut s, Some("codex"), &["claude"]), None);
    for _ in 0..2 {
        let heard = next_named(&mut s, None, &["claude"]);
        assert!(heard.is_some(), "you hear of it and do not take it away");
    }
    let event = next_named(&mut s, Some("claude"), &["claude"]).unwrap();
    let shown = render(&s, &event, "me").unwrap();
    let says = ", an agent that calls itself \"codex\"";
    assert!(shown.frame.contains(says), "{}", shown.frame);
    let mut s = world();
    assert!(next_named(&mut s, None, &["codex"]).is_some());
    assert_eq!(next_named(&mut s, None, &["codex"]), None, "taken");
}

#[test]
fn a_refusal_goes_to_the_agent_it_concerns() {
    let mut s = PadState::default();
    s.note_in("a", note("alice", "one", NOW), LIMITS).unwrap();
    let n = s.received.get_mut("a").unwrap();
    (n.acked, n.answered_by) = (true, Some("codex".into()));
    s.acks_out.insert("k".into(), "a".into());
    s.receipt("k", false, "RateLimited".into(), NOW).unwrap();
    let last = |s: &mut PadState, name| {
        let who = Waiting {
            agent: None,
            name: Some(name),
        };
        s.next_for(1, who, &BTreeSet::new())
    };
    assert_eq!(last(&mut s, "claude"), None);
    assert_eq!(last(&mut s, "codex").unwrap().kind, EventKind::Refused);
    assert_eq!(s.received["a"].answered_by, None);
}

#[test]
fn an_agent_on_this_device_is_one_of_my_own_but_no_other_device() {
    let mut s = PadState::default();
    let mut n = note("me", "x", NOW);
    n.from.device_kind = Some(DeviceKind::ThisMachine);
    n.from_agent = Some("claude".into());
    s.note_in("a", n, LIMITS).unwrap();
    let event = next(&mut s, 0).unwrap();
    let shown = render(&s, &event, "me").unwrap();
    assert_eq!(shown.trust, Trust::OwnDevice);
    assert!(
        shown
            .frame
            .contains("written by another agent on this device")
    );
    assert!(!shown.frame.contains("other device"), "{}", shown.frame);
    s.own_handoffs = true;
    let shown = render(&s, &event, "me").unwrap();
    assert_eq!(shown.trust, Trust::SelfPerson);
    assert!(!shown.frame.contains("YOUR OWN other"), "{}", shown.frame);
}
