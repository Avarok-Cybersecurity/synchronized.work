//! Other programs, for a person whose shell does not know all of theirs: tmux keeps the
//! environment it was started with, which may be older than an installer's change to `PATH`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the agents' installers put their commands: first those under the home directory.
const IN_HOME: [&str; 3] = [".local/bin", ".claude/local", ".opencode/bin"];
const FOR_EVERYONE: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
/// How a program's file may end; `npm` writes `.cmd` files on Windows.
const ENDINGS: &[&str] = if cfg!(windows) {
    &[".exe", ".cmd"]
} else {
    &[""]
};

/// An agent's command: the file to start, and what a person types for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub file: PathBuf,
    pub typed: PathBuf,
}

/// The directories every person's programs may be in, beside their `PATH`.
pub fn for_everyone() -> Vec<PathBuf> {
    FOR_EVERYONE.iter().map(PathBuf::from).collect()
}

/// Where the agent `program` is: in `path`, where its name is enough to type, else where an
/// installer put it, under `home` or in one of `others`.
pub fn agent(
    program: &str,
    path: Option<&OsStr>,
    home: &Path,
    others: &[PathBuf],
    is_file: impl Fn(&Path) -> bool,
) -> Option<Program> {
    let there = |dir: &Path| {
        let mut files = ENDINGS
            .iter()
            .map(|end| dir.join(format!("{program}{end}")));
        files.find(|p| is_file(p))
    };
    if let Some(file) = path.and_then(|p| std::env::split_paths(p).find_map(|dir| there(&dir))) {
        let typed = program.into();
        return Some(Program { file, typed });
    }
    let own = IN_HOME.iter().map(|dir| home.join(dir));
    let file = own
        .chain(others.iter().cloned())
        .find_map(|dir| there(&dir))?;
    let typed = file.clone();
    Some(Program { file, typed })
}

/// The directory `systemctl --user` finds the person's service manager in, to be set where the
/// environment names none, as in a shell opened with `su` or `sudo`.
pub fn runtime_dir(
    set: Option<&OsStr>,
    uid: &str,
    is_dir: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if set.is_some_and(|s| !s.is_empty()) {
        return None;
    }
    Some(Path::new("/run/user").join(uid)).filter(|d| is_dir(d))
}

/// A platform tool, able to reach this person's service manager.
pub fn tool(program: &str) -> Command {
    let mut command = Command::new(program);
    if cfg!(target_os = "linux")
        && let Ok(id) = Command::new("id").arg("-u").output()
    {
        let set = std::env::var_os("XDG_RUNTIME_DIR");
        let uid = String::from_utf8_lossy(&id.stdout);
        if let Some(dir) = runtime_dir(set.as_deref(), uid.trim(), Path::is_dir) {
            command.env("XDG_RUNTIME_DIR", dir);
        }
    }
    command
}
