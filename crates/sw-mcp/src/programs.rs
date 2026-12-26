//! Other programs, for a person whose shell does not know all of theirs: tmux keeps the
//! environment it was started with, which may be older than an installer's change to `PATH`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where Claude Code's installers put `claude`: first those under the home directory.
const IN_HOME: [&str; 2] = [".local/bin", ".claude/local"];
const FOR_EVERYONE: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// What to start `claude` as: its name where `path` has it, else its full path where an
/// installer put it.
pub fn claude(
    path: Option<&OsStr>,
    home: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let file = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let there = |dir: &Path| Some(dir.join(&file)).filter(|p| is_file(p));
    if path.is_some_and(|p| std::env::split_paths(p).any(|dir| there(&dir).is_some())) {
        return Some("claude".into());
    }
    let own = home.and_then(|h| IN_HOME.iter().find_map(|dir| there(&h.join(dir))));
    own.or_else(|| FOR_EVERYONE.iter().find_map(|dir| there(Path::new(dir))))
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
