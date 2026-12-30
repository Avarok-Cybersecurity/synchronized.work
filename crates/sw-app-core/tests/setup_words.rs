#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What Setup shows is what works: the line is the one `tools/one-line-e2e.sh` types on a fresh
//! macOS and a fresh Linux (`one-line.yml`), the Windows lines are the README's, and the coding
//! agents are the ones `sw-mcp setup` knows.

use sw_app_core::talk::{AGENTS, AUDIENCE, LINE, WINDOWS, fingerprint};

const TYPED: &str = include_str!("../../../tools/one-line-e2e.sh");
const README: &str = include_str!("../../../README.md");
const SETUP_AGENTS: &str = include_str!("../../sw-mcp/src/setup_agents.rs");

#[test]
fn the_line_shown_is_the_line_the_runners_type() {
    assert!(TYPED.contains(&format!("\nline='{LINE}'\n")));
    assert!(README.contains(LINE));
}

#[test]
fn the_windows_lines_are_the_documented_ones() {
    let said = format!("`{}`, then `{}`", WINDOWS[0], WINDOWS[1]);
    assert!(README.contains(&said), "{said}");
}

#[test]
fn the_coding_agents_named_are_the_ones_setup_knows() {
    let named = |l: &str| {
        Some(
            l.trim()
                .split_once("=> \"")?
                .1
                .strip_suffix("\",")?
                .to_owned(),
        )
    };
    let label = SETUP_AGENTS.split("fn label(").nth(1).unwrap();
    let label = label.split("\n    }\n").next().unwrap();
    let known: Vec<String> = label.lines().filter_map(named).collect();
    assert_eq!(known, AGENTS);
}

#[test]
fn a_machines_words_are_six_and_none_for_what_is_not_a_key() {
    assert_eq!(fingerprint(&"ab".repeat(32)).len(), 6);
    assert_ne!(fingerprint(&"ab".repeat(32)), fingerprint(&"cd".repeat(32)));
    assert!(fingerprint("not a key").is_empty());
}

#[test]
fn whose_it_is_is_said_in_one_line() {
    assert!(AUDIENCE.starts_with("This shows your own machines and bots."));
    assert!(AUDIENCE.contains("Others who open this tab see theirs."));
}
