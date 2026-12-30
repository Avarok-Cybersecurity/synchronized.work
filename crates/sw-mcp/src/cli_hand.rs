//! `sw-mcp hand …`: hand-offs from a terminal, for scripts and for agents that start no MCP
//! server. Without `--as` it is the person who speaks.

use std::path::Path;

use clap::Subcommand;
use serde_json::Value;
use sw_protocol::agent::AgentName;

use crate::cli_pad::{ask, print};
use crate::hand::words::quoted;
use crate::home::Home;
use crate::ipc::{HandRequest, OfferIn, Request, SayIn};
use crate::serve::hand_tools::files_in;
use crate::terminal::Terminal;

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

const BY_A_PERSON: [&str; 2] = ["answered", "cancelled"];

/// Shows the person what they answer or cancel, and asks for a typed yes; the turn they saw.
fn confirm(
    home: &Home,
    t: &mut impl Terminal,
    hand: &str,
    step: &str,
    text: Option<&str>,
) -> Result<u32, String> {
    if !t.interactive() {
        return Err(format!(
            "your user says {step} at a terminal, by typing yes there, and this is none. An agent says which it is (`--as <name>`)"
        ));
    }
    let list = ask(
        home,
        None,
        Request::Hand(HandRequest::List { over: false }),
        0,
    )?;
    let all = list["hand_offs"].as_array();
    let shown = all.and_then(|all| all.iter().find(|h| h["hand"] == hand));
    let shown =
        shown.ok_or("no open hand-off of that name is known here; see `sw-mcp hand list`")?;
    let turn = shown["turn"].as_u64().and_then(|n| u32::try_from(n).ok());
    let turn = turn.ok_or("the daemon did not say where that hand-off stands")?;
    let word = |v: &Value| quoted(v.as_str().unwrap_or_default());
    t.say(&format!("Job: {}", word(&shown["brief"]["goal"])));
    t.say(&format!(
        "Offered by {} to {}; it is {}",
        word(&shown["offered_by"]),
        word(&shown["offered_to"]),
        word(&shown["state"])
    ));
    let last = shown["said"].as_array().and_then(|all| all.last());
    if let Some(last) = last.filter(|l| l["said"]["text"].is_string()) {
        t.say(&format!(
            "{} said: {}",
            word(&last["by"]),
            word(&last["said"]["text"])
        ));
    }
    t.say(&match text {
        Some(text) => format!("You say {step}: {}", quoted(text)),
        None => format!("You say {step}"),
    });
    let typed = t.ask("Send this as your own word? Type yes to confirm: ")?;
    let yes = typed.is_some_and(|l| l.trim() == "yes");
    yes.then_some(turn).ok_or_else(|| "nothing was sent".into())
}

/// `t` is the person's terminal, needed only for what is said without a name.
pub fn hand(
    home: &Home,
    t: &mut impl Terminal,
    name: Option<&AgentName>,
    cmd: HandCmd,
) -> Result<(), String> {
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
                answer_by_s: answer_by_minutes.saturating_mul(60),
                quiet_s: quiet_minutes.map(|m| m.saturating_mul(60)),
            })
        }
        HandCmd::Say {
            hand,
            step,
            text,
            seen,
            guessed,
            spent,
        } => {
            let confirmed_turn = match name {
                None if BY_A_PERSON.contains(&step.as_str()) => {
                    Some(confirm(home, t, &hand, &step, text.as_deref())?)
                }
                _ => None,
            };
            HandRequest::Say(SayIn {
                hand,
                step,
                text,
                seen,
                guessed,
                spent,
                confirmed_turn,
            })
        }
        HandCmd::List { over } => HandRequest::List { over },
    };
    print(&ask(home, name, Request::Hand(request), 0)?)
}
