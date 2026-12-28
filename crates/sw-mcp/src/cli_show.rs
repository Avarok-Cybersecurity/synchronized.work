//! `sw-mcp project show` and `hide`: says exactly what would be published and who could read it,
//! and publishes only after a yes.

use std::io::{BufRead as _, Write as _};
use std::path::PathBuf;

use clap::Args;
use serde_json::Value;

use crate::daemon::pad_ask_timeout_s;
use crate::home::Home;
use crate::ipc::{Request, call};
use crate::shown::{ShowIn, Wanted};
use crate::work::checkout;

#[derive(Debug, Args)]
pub struct ShowArgs {
    /// Without one: everything this machine shows now.
    #[arg(requires = "label")]
    project: Option<String>,
    /// What to call this checkout. Everyone who can see the project reads it.
    #[arg(long = "as")]
    label: Option<String>,
    /// A name for the whole project, instead of its id (only its owner can give one).
    #[arg(long)]
    board: Option<String>,
    /// Also publish each agent's one-line summary and branch. Run it again without this to stop.
    #[arg(long)]
    with_summaries: bool,
    /// Do it without asking.
    #[arg(long)]
    yes: bool,
    #[arg(long, default_value = ".")]
    path: PathBuf,
}

#[derive(Debug, Args)]
pub struct HideArgs {
    project: String,
    /// Do it without asking.
    #[arg(long)]
    yes: bool,
    #[arg(long, default_value = ".")]
    path: PathBuf,
}

fn print(v: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

fn agreed(question: &str) -> Result<bool, String> {
    eprint!("{question} [y/N] ");
    std::io::stderr().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    let read = std::io::stdin().lock().read_line(&mut answer);
    read.map_err(|e| e.to_string())?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn change(home: &Home, s: ShowIn, yes: bool, question: &str) -> Result<(), String> {
    let preview = call(home.ipc(), &Request::ShowPreview(s.clone()), 0)?;
    if !yes {
        eprintln!(
            "{}",
            serde_json::to_string_pretty(&preview).map_err(|e| e.to_string())?
        );
        if !agreed(question)? {
            return Err("nothing was changed".into());
        }
    }
    print(&call(
        home.ipc(),
        &Request::ProjectShow(s),
        pad_ask_timeout_s(),
    )?)
}

pub fn show(home: &Home, a: ShowArgs) -> Result<(), String> {
    let (Some(project), Some(label)) = (a.project, a.label) else {
        return print(&call(home.ipc(), &Request::ShowList, 0)?);
    };
    let s = ShowIn {
        project,
        repo: checkout::read(&a.path)?.repo,
        wanted: Some(Wanted {
            label,
            summaries: a.with_summaries,
            board: a.board,
        }),
    };
    change(home, s, a.yes, "Publish this?")
}

pub fn hide(home: &Home, a: HideArgs) -> Result<(), String> {
    let s = ShowIn {
        project: a.project,
        repo: checkout::read(&a.path)?.repo,
        wanted: None,
    };
    change(home, s, a.yes, "Stop showing this checkout?")
}
