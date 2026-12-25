//! `sw-mcp work …`, `sw-mcp device …` and `sw-mcp project link`: announcing work from a script
//! or by hand, the devices on this account, and which repositories a project may see.

use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde_json::Value;

use crate::daemon::pad_ask_timeout_s;
use crate::home::Home;
use crate::ipc::{Request, call};
use crate::serve::work_tools::work_in;
use crate::work::checkout;

#[derive(Debug, Subcommand)]
pub enum WorkCmd {
    /// Say what you are doing in this checkout; prints what everyone else is doing.
    Announce {
        /// A name for this piece of work on this machine; release it by the same name.
        #[arg(long)]
        agent: String,
        /// How long it stands unless announced again.
        #[arg(long)]
        minutes: u64,
        #[arg(long)]
        summary: String,
        /// Files or directories, from the repository's root.
        files: Vec<String>,
    },
    /// Say how far announced work is, in bare numbers.
    Progress {
        #[arg(long)]
        agent: String,
        #[arg(long)]
        done: u32,
        #[arg(long)]
        total: u32,
    },
    /// Whether anyone is on these files or this branch.
    Check { files: Vec<String> },
    /// What everyone is working on.
    List,
    Release {
        #[arg(long)]
        agent: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum DeviceCmd {
    /// Your devices, with their fingerprint words.
    List,
    /// Sign a device out for good: it forgets its keys and notes, and nothing new is readable
    /// there. Use this for a lost machine too.
    SignOut {
        /// Its name, `name#tag`, or key, as `sw-mcp device list` shows them.
        device: String,
        /// It was never out of your hands (you are retiring it): the people it let into your
        /// projects stay in, and the machines it signed out are signed out again. Without this
        /// those people are out until you confirm them, and you are told of those machines.
        #[arg(long)]
        keep_members: bool,
    },
}

fn print(v: &Value) -> Result<(), String> {
    println!(
        "{}",
        serde_json::to_string_pretty(v).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn work(home: &Home, cmd: WorkCmd) -> Result<(), String> {
    let here = Path::new(".");
    let request = match cmd {
        WorkCmd::Announce {
            agent,
            minutes,
            summary,
            files,
        } => Request::WorkAnnounce {
            work: work_in(agent, here, &files, summary)?,
            lease_s: minutes.saturating_mul(60),
        },
        WorkCmd::Progress { agent, done, total } => Request::WorkProgress { agent, done, total },
        WorkCmd::Check { files } => Request::WorkCheck {
            // Never announced: the name only has to differ from every agent's.
            work: work_in("(this terminal)".into(), here, &files, String::new())?,
        },
        WorkCmd::List => Request::WorkList,
        WorkCmd::Release { agent } => Request::WorkRelease { agent },
    };
    print(&call(home.ipc(), &request, 0)?)
}

pub fn device(home: &Home, cmd: DeviceCmd) -> Result<(), String> {
    match cmd {
        DeviceCmd::List => print(&call(home.ipc(), &Request::Devices, 0)?),
        DeviceCmd::SignOut {
            device,
            keep_members: keep,
        } => {
            let request = Request::DeviceSignOut { device, keep };
            print(&call(home.ipc(), &request, pad_ask_timeout_s())?)
        }
    }
}

/// Shares, or stops sharing, the work announced in the checkout at `path` with a project.
pub fn link(home: &Home, project: String, path: PathBuf, on: bool) -> Result<(), String> {
    let repo = checkout::read(&path)?.repo;
    print(&call(
        home.ipc(),
        &Request::ProjectLink { project, repo, on },
        0,
    )?)
}
