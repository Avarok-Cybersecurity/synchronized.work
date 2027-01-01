#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What `sw-mcp setup` offers and says: each agent by itself, and the devices there are.

mod support;

use support::setup_bench::*;
use support::typed::Typed;
use sw_mcp::setup::run;
use sw_mcp::setup_agents::{Agent, Standing};

/// The app is one of the devices, but no second machine.
#[tokio::test]
async fn the_app_is_listed_as_what_it_is() {
    let mut b = fresh();
    let mut seen = machines(true, &[("build-box", true), ("phone", false)]);
    seen.devices[1].app = true;
    b.looks = vec![seen];
    let mut t = Typed::person(&["n", "n", "n"]);
    run(&mut t, &mut b, false).await.unwrap();
    let said = &t.said;
    assert!(
        said.contains("  build-box  (this one)\n  phone  (the synchronized.work app: gets a copy"),
        "{said}"
    );
    assert!(
        said.contains("Run the same line on your next machine"),
        "{said}"
    );
}

#[tokio::test]
async fn each_agent_that_is_here_is_one_question_and_a_file_is_named_before_it_is_written() {
    let mut host = fresh();
    let not_added = |a| (a, Standing::NotAdded);
    host.agents = vec![
        not_added(Agent::ClaudeCode),
        not_added(Agent::Cursor),
        not_added(Agent::OpenCode),
        (Agent::Codex, Standing::Unclear("no".into())),
        not_added(Agent::Gemini),
    ];
    host.grok_bot = true;
    let mut t = Typed::person(&["", "", "y", "", "y", "n"]);
    let e = run(&mut t, &mut host, false).await.unwrap_err();
    assert_eq!(t.lines.len(), 0, "one question each");
    assert_eq!(host.did[3..], ["claude", "cursor", "opencode"]);
    assert!(e.contains("not finished: OpenCode, Codex."), "{e}");
    for said in [
        "Cursor: add synchronized.work to all your sessions? This writes to ~/.cursor/mcp.json. [Y/n]",
        "OpenCode: could not add it: OpenCode did not take it",
        "Codex: could not read its settings, so they stay as they are: no",
        "Gemini CLI: not added. To do it later: gemini mcp add ...",
        "Notes: only Claude Code is shown one as it arrives. In Cursor, ask",
        "Grok Bot: nothing changed.",
        "`sw-mcp wake set grok-bot --url",
    ] {
        assert!(t.said.contains(said), "{said}: {}", t.said);
    }
    let mut alone = fresh();
    let mut t = Typed::person(&["", "", ""]);
    run(&mut t, &mut alone, false).await.unwrap();
    assert!(
        !t.said.contains("Grok Bot") && !t.said.contains("Notes:"),
        "control"
    );
}
