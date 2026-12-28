//! The onboarding commands for a terminal: create a project, invite a person, spend an invite,
//! and answer the people who spent one. Each is one request to the running daemon.

use clap::Subcommand;
use serde_json::Value;

use crate::daemon::pad_ask_timeout_s;
use crate::home::Home;
use crate::ipc::{Request, call};

#[derive(Debug, Subcommand)]
pub enum ProjectCmd {
    /// Create a project you own (its scratchpad keeps notes for 7 days).
    Create { name: String },
    /// The projects this device created or asked to join.
    List,
    /// Decide who is in a project you own, in a list you sign. Joining through an invite does
    /// this for you; use it to remove someone, or to confirm members from before 0.3.0.
    Members {
        project: String,
        /// The id of a person to confirm, as `sw-mcp pad members` shows it.
        #[arg(long)]
        confirm: Vec<String>,
        /// The id of a person to remove: nothing written later is readable to them.
        #[arg(long)]
        remove: Vec<String>,
    },
    /// Say who owns a project, after comparing their fingerprint with them. Only needed when
    /// the device that joined it was signed out.
    Owner {
        project: String,
        /// The owner's id.
        owner: String,
    },
    /// Show the project's members what your agents do in this checkout (repository, branch,
    /// files, summary). Without a link, only your own devices see it.
    Link {
        project: String,
        #[arg(long, default_value = ".")]
        path: std::path::PathBuf,
    },
    /// Stop showing them.
    Unlink {
        project: String,
        #[arg(long, default_value = ".")]
        path: std::path::PathBuf,
    },
    /// Show live progress of this checkout in the project's tab: a name you choose, whether an
    /// agent works there, when it last did, and bare counts. Lists all of it and asks first.
    Show(crate::cli_show::ShowArgs),
    /// Stop, and delete it at the server.
    Hide(crate::cli_show::HideArgs),
}

#[derive(Debug, Subcommand)]
pub enum InviteCmd {
    /// A one-time invite code for one person; send it to them privately.
    Create {
        project: String,
        /// How long it can be spent: 1 to 168 hours.
        #[arg(long)]
        valid_hours: u64,
    },
    /// Ask to join a project with the invite code you were sent.
    Redeem {
        code: String,
        /// A short note for the owner.
        #[arg(long, default_value = "")]
        note: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum JoinCmd {
    /// Requests waiting for your answer.
    List {
        #[arg(long)]
        project: Option<String>,
    },
    /// Admit the person who made this request.
    Accept { request_id: String },
    /// Refuse it.
    Refuse {
        request_id: String,
        #[arg(long)]
        reason: Option<String>,
    },
}

fn ask(home: &Home, request: Request) -> Result<(), String> {
    let v: Value = call(home.ipc(), &request, pad_ask_timeout_s())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn project(home: &Home, cmd: ProjectCmd) -> Result<(), String> {
    ask(
        home,
        match cmd {
            ProjectCmd::Create { name } => Request::ProjectCreate { name },
            ProjectCmd::List => Request::ProjectList,
            ProjectCmd::Members {
                project,
                confirm,
                remove,
            } => {
                if confirm.is_empty() && remove.is_empty() {
                    return Err("name someone with --confirm or --remove".into());
                }
                Request::ProjectMembers {
                    project,
                    confirm,
                    remove,
                }
            }
            ProjectCmd::Owner { project, owner } => Request::ProjectOwner { project, owner },
            ProjectCmd::Show(a) => return crate::cli_show::show(home, a),
            ProjectCmd::Hide(a) => return crate::cli_show::hide(home, a),
            ProjectCmd::Link { project, path } => {
                return crate::cli_work::link(home, project, path, true);
            }
            ProjectCmd::Unlink { project, path } => {
                return crate::cli_work::link(home, project, path, false);
            }
        },
    )
}

pub fn invite(home: &Home, cmd: InviteCmd) -> Result<(), String> {
    ask(
        home,
        match cmd {
            InviteCmd::Create {
                project,
                valid_hours,
            } => Request::InviteCreate {
                project,
                valid_hours,
            },
            InviteCmd::Redeem { code, note } => Request::InviteRedeem { code, note },
        },
    )
}

pub fn join(home: &Home, cmd: JoinCmd) -> Result<(), String> {
    let request = match cmd {
        JoinCmd::List { project } => Request::JoinRequests { project },
        JoinCmd::Accept { request_id } => Request::JoinAnswer {
            request_id,
            accept: true,
            reason: None,
        },
        JoinCmd::Refuse { request_id, reason } => Request::JoinAnswer {
            request_id,
            accept: false,
            reason,
        },
    };
    ask(home, request)
}

/// A link code for the synchronized.work Citadel App, bound to `project`.
pub fn link_code(home: &Home, project: String) -> Result<(), String> {
    ask(home, Request::LinkCode { project })
}
