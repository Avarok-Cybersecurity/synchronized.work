//! `sw-mcp` (design §9): the synchronized.work MCP on a person's machine.
//!
//! Pure decisions — the gate, the provenance frame, the status projection, sign-in, the
//! allowlist format and every outbound message — sit beside the adapters that do I/O: the
//! Citadel session, the issuer over HTTPS, `~/.synchronized/`, the daemon's local endpoint (a
//! Unix socket, or a named pipe on Windows) and stdio.

pub mod adapters;
pub mod bell;
pub mod cli;
pub mod cli_hand;
pub mod cli_onboard;
pub mod cli_pad;
pub mod cli_show;
pub mod cli_sign_in;
pub mod cli_wake;
pub mod cli_work;
pub mod config;
pub mod daemon;
pub mod frame;
pub mod gate;
pub mod hand;
pub mod home;
pub mod hook;
pub mod ipc;
pub mod keys;
pub mod logging;
pub mod outbound;
pub mod pad;
/// This build, as a daemon tells it to the command that asks.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod programs;
pub mod projects;
pub mod serve;
pub mod service;
pub mod session;
pub mod setup;
pub mod setup_agents;
pub mod setup_agents_host;
pub mod setup_entry;
pub mod setup_host;
pub mod shown;
pub mod signin;
pub mod status;
pub mod store;
pub mod terminal;
pub mod trust;
pub mod work;
