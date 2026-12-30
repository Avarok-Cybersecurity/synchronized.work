//! `sw-mcp hand …`: hand-offs from a terminal, for scripts and for agents that start no MCP
//! server. Without `--as` it is the person who speaks.

use std::path::Path;

use clap::Subcommand;
use sw_protocol::agent::AgentName;

use crate::cli_pad::{ask, print};
use crate::home::Home;
use crate::ipc::{HandRequest, OfferIn, Request, SayIn};
use crate::serve::hand_tools::files_in;

#[derive(Debug, Subcommand)]
pub enum HandCmd {
    /// Offer a job to one agent.
    Offer {
        /// `machine/agent`, also on this machine.
        #[arg(long)]
        to: String,
        /// The job in one line.
        #[arg(long)]
        goal: String,
        /// What must be true, and what you want to see, for it to be done.
        #[arg(long)]
        done_means: String,
        /// Minutes until you want to know that it was taken.
        #[arg(long)]
        answer_by_minutes: u64,
        /// Minutes without a sign of life before you are told; this machine's usual number if
        /// omitted.
        #[arg(long)]
        quiet_minutes: Option<u64>,
        /// What is already known.
        #[arg(long)]
        known: Option<String>,
        /// How much time or money it may take.
        #[arg(long)]
        limits: Option<String>,
        #[arg(long)]
        not_to_touch: Option<String>,
        /// Files or directories it changes, from this checkout's root.
        files: Vec<String>,
    },
    /// Say where a job stands.
    Say {
        /// The hand-off's name, as `hand list` shows it.
        hand: String,
        /// taken, declined, asks, asks_owner, finished; or answered, checked, sent_back, cancelled.
        step: String,
        /// The reason, the question or the answer.
        #[arg(long)]
        text: Option<String>,
        /// Something observed, with its evidence; repeat it. `finished` needs one.
        #[arg(long)]
        seen: Vec<String>,
        /// Something supposed; repeat it.
        #[arg(long)]
        guessed: Vec<String>,
        /// What it took, in time, tokens or money.
        #[arg(long)]
        spent: Option<String>,
    },
    /// The jobs offered to and by this agent, or all of them.
    List {
        /// Also those that ended.
        #[arg(long)]
        over: bool,
    },
}

pub fn hand(home: &Home, name: Option<&AgentName>, cmd: HandCmd) -> Result<(), String> {
    let request = match cmd {
        HandCmd::Offer {
            to,
            goal,
            done_means,
            answer_by_minutes,
            quiet_minutes,
            known,
            limits,
            not_to_touch,
            files,
        } => {
            let (repo, files) = files_in(Path::new("."), &files)?;
            HandRequest::Offer(OfferIn {
                to,
                goal,
                known,
                repo,
                files,
                limits,
                not_to_touch,
                done_means,
                answer_by_minutes,
                quiet_minutes,
            })
        }
        HandCmd::Say {
            hand,
            step,
            text,
            seen,
            guessed,
            spent,
        } => HandRequest::Say(SayIn {
            hand,
            step,
            text,
            seen,
            guessed,
            spent,
        }),
        HandCmd::List { over } => HandRequest::List { over },
    };
    print(&ask(home, name, Request::Hand(request), 0)?)
}
