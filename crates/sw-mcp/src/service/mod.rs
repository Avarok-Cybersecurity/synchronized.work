//! `sw-mcp service …`: running the daemon from login on, only when its user asks. What each
//! platform needs is a [`Plan`] built by pure code (tested on every platform); [`apply`] is
//! the one place that writes the file and runs the platform's own tool.

mod plans;

use std::path::{Path, PathBuf};
use std::process::Command;

use clap::Subcommand;

pub use plans::{launchd, systemd, windows};

use crate::programs::tool;

#[derive(Debug, Subcommand)]
pub enum ServiceCmd {
    /// Start the daemon now and at every login of this user.
    Install,
    /// Stop it and no longer start it at login.
    Uninstall,
    /// What the platform says about it.
    Status,
    /// Print what `install` would write and run, and change nothing.
    Print,
}

/// One command of the platform's own tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub program: &'static str,
    pub args: Vec<String>,
    /// It may fail, because it undoes something that may not be there.
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The file `install` writes and `uninstall` removes.
    pub file: Option<(PathBuf, String)>,
    pub install: Vec<Step>,
    pub uninstall: Vec<Step>,
    pub status: Step,
    /// Whether installing also starts it, rather than only the next login.
    pub starts_now: bool,
    /// What the user has to know after installing.
    pub note: &'static str,
}

/// This platform's plan for the daemon `exe --home <home>`.
fn here(exe: &Path, home: &Path) -> Result<Plan, String> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{name} is not set"))
    };
    if cfg!(target_os = "macos") {
        let uid = output("id", &["-u"])?;
        let dir = var("HOME")?.join("Library").join("LaunchAgents");
        Ok(launchd(exe, home, &dir, uid.trim()))
    } else if cfg!(target_os = "linux") {
        let base = match std::env::var_os("XDG_CONFIG_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => var("HOME")?.join(".config"),
        };
        Ok(systemd(exe, home, &base.join("systemd").join("user")))
    } else if cfg!(windows) {
        Ok(windows(exe, home))
    } else {
        Err("no login service for this platform; run `sw-mcp daemon` yourself".into())
    }
}

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn apply(steps: &[Step]) -> Result<(), String> {
    for step in steps {
        let mut command = tool(step.program);
        command.args(&step.args);
        if step.optional {
            command.stderr(std::process::Stdio::null());
        }
        let status = command
            .status()
            .map_err(|e| format!("{}: {e}", step.program))?;
        if !status.success() && !step.optional {
            return Err(format!(
                "{} {} failed: {status}",
                step.program,
                step.args.join(" ")
            ));
        }
    }
    Ok(())
}

fn plan(home: &Path) -> Result<Plan, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let home = std::path::absolute(home).map_err(|e| e.to_string())?;
    here(&exe, &home)
}

/// Whether the platform has the service now, and it is running where the platform says so.
pub fn installed(home: &Path) -> Result<bool, String> {
    let status = plan(home)?.status;
    let out = tool(status.program)
        .args(&status.args)
        .output()
        .map_err(|e| format!("{}: {e}", status.program))?;
    Ok(out.status.success())
}

/// Registers the service; answers whether it is running now, or only from the next login on.
pub fn install(home: &Path) -> Result<bool, String> {
    let plan = plan(home)?;
    if let Some((path, text)) = &plan.file {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    apply(&plan.install)?;
    Ok(plan.starts_now)
}

pub fn run(home: &Path, cmd: &ServiceCmd) -> Result<(), String> {
    let plan = plan(home)?;
    match cmd {
        ServiceCmd::Print => {
            if let Some((path, text)) = &plan.file {
                println!("# {}\n{text}", path.display());
            }
            for s in &plan.install {
                println!("{} {}", s.program, s.args.join(" "));
            }
            Ok(())
        }
        ServiceCmd::Install => {
            install(home)?;
            println!("{}", plan.note);
            Ok(())
        }
        ServiceCmd::Uninstall => {
            apply(&plan.uninstall)?;
            match &plan.file {
                Some((path, _)) => crate::home::remove_if_present(path).map_err(|e| e.to_string()),
                None => Ok(()),
            }
        }
        ServiceCmd::Status => apply(std::slice::from_ref(&plan.status)),
    }
}
