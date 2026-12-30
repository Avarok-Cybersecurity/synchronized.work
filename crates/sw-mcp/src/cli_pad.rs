//! `sw-mcp pad …`: the scratchpad from a terminal. `wait` is the wake-up path that works in
//! any Claude Code: run it under the Monitor tool or as a background command; it prints the
//! next event as one JSON line and exits, and the agent re-arms it with that event's cursor.

use std::process::ExitCode;

use clap::Subcommand;
use serde_json::Value;
use sw_protocol::agent::AgentName;

use crate::home::Home;
use crate::ipc::{NOT_A_REQUEST, Request, call};

/// The exit status of a `wait` that timed out with no event (re-arm with the same cursor).
pub const WAIT_TIMEOUT_EXIT: u8 = 3;

#[derive(Debug, Subcommand)]
pub enum PadCmd {
    /// Block until the next event after `--after` and print it as one JSON line.
    Wait {
        /// The cursor of the last event handled; 0 the first time.
        #[arg(long)]
        after: u64,
        /// Give up after this many seconds (exit 3); keep it under the Monitor's deadline.
        #[arg(long)]
        timeout_s: u64,
        /// Also wake for what is meant for this agent alone (the agent_id work_announce gave).
        #[arg(long)]
        agent: Option<String>,
    },
    /// Print every event from `--after` on, each as one JSON line, until stopped: for one
    /// Monitor that stays up. A line with `error` says that the daemon cannot be reached, once.
    Follow {
        /// The cursor of the last event handled; 0 the first time.
        #[arg(long)]
        after: u64,
        /// Also what is meant for this agent alone (its `--agent` name, or its agent_id).
        #[arg(long)]
        agent: Option<String>,
    },
    /// Leave a note for your own other devices (or, with --project, for its members).
    Post {
        body: String,
        #[arg(long)]
        project: Option<String>,
        /// A device, one agent on a device (`machine/agent`, also on this one), or a member; repeat
        /// it for several. Omit it for everyone.
        #[arg(long)]
        to: Vec<String>,
    },
    /// The project's members, with their fingerprint words and verified Devices.
    Members { project: Option<String> },
    /// Let notes from your own other devices count as hand-offs on this one.
    TrustOwnDevices,
    /// Treat them as information only again (the default).
    UntrustOwnDevices,
    /// Notes waiting for an ack, and notes sent with their acks.
    Inbox {
        #[arg(long)]
        project: Option<String>,
    },
    /// Acknowledge a received note.
    Ack {
        note_id: String,
        #[arg(long)]
        reply: Option<String>,
    },
    /// Trust hand-offs from a sender's machines, never from their app, after comparing
    /// fingerprint words with them.
    Trust {
        id_fp: String,
        #[arg(long)]
        label: String,
    },
    /// Stop trusting a sender: their notes are suggestions only again.
    Untrust { id_fp: String },
}

/// Asks the daemon, as the agent `name` if there is one.
pub(crate) fn ask(
    home: &Home,
    name: Option<&AgentName>,
    request: Request,
    blocks_for_s: u64,
) -> Result<Value, String> {
    let request = match name {
        Some(n) => Request::As {
            name: n.to_string(),
            request: Box::new(request),
        },
        None => request,
    };
    call(home.ipc(), &request, blocks_for_s).map_err(|e| {
        if name.is_some() && e.starts_with(NOT_A_REQUEST) {
            "the daemon that runs is an older version, without names for agents; `sw-mcp setup` restarts it".into()
        } else {
            e
        }
    })
}

pub(crate) fn print(v: &Value) -> Result<(), String> {
    println!("{}", serde_json::to_string(v).map_err(|e| e.to_string())?);
    Ok(())
}

/// How long one of `follow`'s waits lasts, and how long it rests while the daemon is away.
const FOLLOW_WAIT_S: u64 = 600;
const FOLLOW_REST: std::time::Duration = std::time::Duration::from_secs(5);

fn follow(
    home: &Home,
    name: Option<&AgentName>,
    mut after: u64,
    agent: Option<String>,
) -> Result<(), String> {
    let mut away = false;
    loop {
        let request = Request::PadWait {
            after,
            max_wait_s: FOLLOW_WAIT_S,
            agent: agent.clone(),
        };
        match ask(home, name, request, FOLLOW_WAIT_S) {
            Ok(v) => {
                away = false;
                if v.get("timeout").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                print(&v)?;
                after = v
                    .get("cursor")
                    .and_then(Value::as_u64)
                    .ok_or("the daemon sent an event without a cursor")?;
            }
            Err(e) => {
                if !away {
                    print(&serde_json::json!({ "error": e }))?;
                }
                away = true;
                std::thread::sleep(FOLLOW_REST);
            }
        }
    }
}

pub fn run(home: &Home, name: Option<&AgentName>, cmd: PadCmd) -> Result<ExitCode, String> {
    let socket = home.ipc();
    match cmd {
        PadCmd::Wait {
            after,
            timeout_s,
            agent,
        } => {
            let v = ask(
                home,
                name,
                Request::PadWait {
                    after,
                    max_wait_s: timeout_s,
                    agent,
                },
                timeout_s,
            )?;
            print(&v)?;
            if v.get("timeout").and_then(Value::as_bool) == Some(true) {
                return Ok(ExitCode::from(WAIT_TIMEOUT_EXIT));
            }
        }
        PadCmd::Follow { after, agent } => follow(home, name, after, agent)?,
        PadCmd::Post { body, project, to } => {
            let request = Request::PadPost {
                project,
                to: (!to.is_empty()).then_some(to),
                body,
                refs: Vec::new(),
            };
            print(&ask(
                home,
                name,
                request,
                crate::daemon::pad_ask_timeout_s(),
            )?)?
        }
        PadCmd::TrustOwnDevices => print(&call(socket, &Request::PadTrustOwn { on: true }, 0)?)?,
        PadCmd::UntrustOwnDevices => print(&call(socket, &Request::PadTrustOwn { on: false }, 0)?)?,
        PadCmd::Members { project } => print(&call(
            socket,
            &Request::PadMembers { project },
            crate::daemon::pad_ask_timeout_s(),
        )?)?,
        PadCmd::Inbox { project } => print(&ask(home, name, Request::PadInbox { project }, 0)?)?,
        PadCmd::Ack { note_id, reply } => {
            print(&ask(home, name, Request::PadAck { note_id, reply }, 0)?)?
        }
        PadCmd::Trust { id_fp, label } => {
            let words = crate::trust::fingerprint_words(&sw_crypto::sha3_256(id_fp.as_bytes()));
            println!("Sender {id_fp} ({label:?})\nFingerprint: {words}");
            println!(
                "Their notes will be shown to your agent as hand-offs from a trusted colleague (still under your own permissions).\nThis covers their machines, not their synchronized.work app: what is written there stays untrusted."
            );
            if !crate::cli::confirm("Did they read you exactly these six words?")? {
                return Err("not trusted".into());
            }
            print(&call(
                socket,
                &Request::PadTrust {
                    id_fp,
                    label: Some(label),
                },
                0,
            )?)?;
        }
        PadCmd::Untrust { id_fp } => {
            print(&call(socket, &Request::PadTrust { id_fp, label: None }, 0)?)?
        }
    }
    Ok(ExitCode::SUCCESS)
}
