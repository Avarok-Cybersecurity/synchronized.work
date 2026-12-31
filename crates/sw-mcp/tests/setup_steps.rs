#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `sw-mcp setup`: it does what is missing, says what it did, and does nothing twice. The machine is
//! a stand-in that records what was asked of it; `tests/tmux_sign_in.rs` runs the real one.

mod support;

use support::setup_bench::*;
use support::typed::Typed;
use sw_mcp::setup::run;
use sw_mcp::setup_agents::{Agent, Standing};

#[tokio::test]
async fn it_does_everything_once_and_lists_the_machines() {
    let mut host = fresh();
    let mut t = Typed::person(&["", "y", "YES"]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["sign in", "service", "linger", "claude"]);
    assert!(t.said.contains("  build-box  (this one)\n  laptop\n"));
    assert!(t.said.contains("Service: installed and running."));
    assert!(t.said.contains("This machine is ready"));

    host.did.clear();
    let mut again = Typed::person(&[]);
    run(&mut again, &mut host, false).await.unwrap();
    assert!(host.did.is_empty(), "nothing is done twice");
    for done in ["done, account 3for", "already set up", "already added"] {
        assert!(again.said.contains(done), "{done}: {}", again.said);
    }
}

#[tokio::test]
async fn a_service_that_starts_at_the_next_login_is_not_called_running() {
    let mut host = Bench {
        starts_now: false,
        ..fresh()
    };
    let mut t = Typed::person(&["", "", ""]);
    run(&mut t, &mut host, false).await.unwrap();
    assert!(t.said.contains("starts at your next login"), "{}", t.said);
    assert!(!t.said.contains("installed and running"));
}

#[tokio::test]
async fn no_is_respected_and_an_unclear_answer_is_asked_again() {
    let mut host = fresh();
    let mut t = Typed::person(&["what?", "n", "no"]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["sign in"]);
    assert!(t.said.contains("Please answer y or n."));
    assert!(t.said.contains("claude mcp add ..."), "how to do it later");
}

#[tokio::test]
async fn without_a_terminal_it_asks_nothing_and_does_nothing() {
    let mut host = fresh();
    let e = run(&mut Typed::default(), &mut host, false).await;
    assert!(e.unwrap_err().contains("not a terminal"));
    assert!(host.did.is_empty());
    let mut t = Typed::default();
    run(&mut t, &mut host, true).await.unwrap();
    assert_eq!(host.did.len(), 4, "--yes accepts every offer");
}

#[tokio::test]
async fn a_step_that_fails_is_named_and_the_others_still_run() {
    let mut host = fresh();
    host.service_fails = true;
    let mut t = Typed::person(&["", "", ""]);
    let e = run(&mut t, &mut host, false).await.unwrap_err();
    assert!(e.contains("the service") && !e.contains("Claude"), "{e}");
    assert_eq!(host.did, ["sign in", "claude"]);
    assert!(t.said.contains("systemctl: not found"));
    assert!(!t.said.contains("This machine is ready"));
}

#[tokio::test]
async fn it_is_not_ready_until_the_node_knows_this_machine() {
    for looks in [
        vec![],
        vec![machines(false, &[("build-box", true)])],
        vec![machines(true, &[("laptop", false)])],
    ] {
        let mut host = Bench { looks, ..fresh() };
        let e = run(&mut Typed::person(&["", "", ""]), &mut host, false).await;
        assert!(e.unwrap_err().contains("reaching synchronized.work"));
    }
}

#[tokio::test]
async fn it_says_why_the_node_was_not_reached() {
    let mut refused = machines(false, &[("build-box", true)]);
    refused.offline_because = Some("this sw-mcp is too old".into());
    let mut host = Bench {
        looks: vec![refused],
        ..fresh()
    };
    let mut t = Typed::person(&["", "", ""]);
    let _named = run(&mut t, &mut host, false).await.unwrap_err();
    assert!(t.said.contains("this sw-mcp is too old"), "{}", t.said);
}

#[tokio::test]
async fn a_machine_with_no_agent_and_no_linger_question_is_ready_too() {
    let mut host = Bench {
        agents: vec![],
        lingers: None,
        ..fresh()
    };
    let mut t = Typed::person(&[""]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["sign in", "service"]);
    let none = "found none of Claude Code, Cursor, OpenCode, Codex, Gemini CLI here";
    assert!(t.said.contains(none), "{}", t.said);
}

#[tokio::test]
async fn after_an_update_the_service_is_restarted_without_a_question() {
    let mut host = Bench {
        account: Some("3for-j6ft".into()),
        service: true,
        another_build: true,
        lingers: Some(true),
        agents: vec![(Agent::ClaudeCode, Standing::Added)],
        ..fresh()
    };
    let mut t = Typed::person(&[]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["service"]);
    assert!(t.said.contains("Service: restarted, to run this version."));
}
