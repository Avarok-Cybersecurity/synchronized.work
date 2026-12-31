//! `sw-mcp wake …`: how to wake an agent that does not wait for events, by a web request that
//! starts it. The daemon keeps the address and the key and rings by itself.

use std::io::{BufRead as _, IsTerminal as _};

use clap::Subcommand;
use serde_json::Value;
use sw_protocol::agent::AgentName;
use zeroize::Zeroizing;

use crate::bell::address::Address;
use crate::bell::door::TIMEOUT_S;
use crate::bell::secret::Secret;
use crate::cli_pad::print;
use crate::home::Home;
use crate::ipc::{NOT_A_REQUEST, Request, WakeRequest, call};
use crate::terminal::Stdio;

#[derive(Debug, Subcommand)]
pub enum WakeCmd {
    /// Wake this agent by a POST to an address of its own. The key it wants (as `Authorization:
    /// Bearer`) is asked for, or read as one line from standard input.
    Set {
        agent: AgentName,
        /// The address, with https://.
        #[arg(long)]
        url: String,
        /// The agent has an address already: use this one instead.
        #[arg(long)]
        replace: bool,
    },
    /// Who is woken where, when that was last done and what came of it.
    List,
    /// Ring now, and say what came of it.
    Test { agent: AgentName },
    /// Stop waking this agent, and forget its key.
    Remove { agent: AgentName },
}

fn ask(home: &Home, request: WakeRequest, blocks_for_s: u64) -> Result<Value, String> {
    call(home.ipc(), &Request::Wake(request), blocks_for_s).map_err(|e| {
        if e.starts_with(NOT_A_REQUEST) {
            "the daemon that runs is an older version, which cannot wake agents; `sw-mcp setup` restarts it".into()
        } else {
            e
        }
    })
}

fn read_key(agent: &AgentName) -> Result<Secret, String> {
    if std::io::stdin().is_terminal() {
        let prompt = format!("The key for {agent} (it is not shown): ");
        return Stdio { to_stderr: true }.ask_hidden(&prompt);
    }
    let mut line = Zeroizing::new(String::new());
    let read = std::io::stdin().lock().read_line(&mut line);
    read.map_err(|e| e.to_string())?;
    Ok(Secret::new(&line))
}

pub fn run(home: &Home, cmd: WakeCmd) -> Result<(), String> {
    match cmd {
        WakeCmd::Set {
            agent,
            url,
            replace,
        } => {
            // Before the key is asked for; the daemon checks it again.
            Address::parse(&url)?;
            let request = WakeRequest::Set {
                key: read_key(&agent)?,
                agent: agent.to_string(),
                url: url.into(),
                replace,
            };
            print(&ask(home, request, 0)?)
        }
        WakeCmd::List => print(&ask(home, WakeRequest::List, 0)?),
        WakeCmd::Test { agent } => {
            let agent = agent.to_string();
            print(&ask(home, WakeRequest::Test { agent }, TIMEOUT_S)?)
        }
        WakeCmd::Remove { agent } => {
            let agent = agent.to_string();
            print(&ask(home, WakeRequest::Remove { agent }, 0)?)
        }
    }
}
