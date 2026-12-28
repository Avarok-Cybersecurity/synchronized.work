//! The coding agents on this machine: which there are, and adding this server to one. A file is
//! changed only for an agent without a command of its own, and is otherwise left as it was.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use crate::home::write_private;
use crate::programs::Program;
use crate::setup::MCP_NAME;
use crate::setup_agents::{Agent, Settings, Standing};
use crate::setup_entry;

/// An agent that asks something instead of answering is given up on.
const PATIENCE: Duration = Duration::from_secs(60);

/// Where this person's agents are looked for.
#[derive(Debug)]
pub struct Place {
    pub home: PathBuf,
    pub path: Option<std::ffi::OsString>,
    /// More directories with programs ([`crate::programs::for_everyone`]).
    pub others: Vec<PathBuf>,
}

/// Succeeds if the command did; else says what it printed. It runs with the home and the path
/// of `at`, so that it changes the settings that are looked at here.
async fn quiet(program: &Path, args: &[&str], at: &Place) -> Result<(), String> {
    let mut run = tokio::process::Command::new(program);
    run.args(args)
        .env("HOME", &at.home)
        // An agent may add to a project's settings if it is started in one.
        .current_dir(&at.home)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if let Some(path) = &at.path {
        run.env("PATH", path);
    }
    let out = tokio::time::timeout(PATIENCE, run.output())
        .await
        .map_err(|_| format!("{} did not finish", program.display()))?
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Replaces the file at `path`, or the one a link there names, keeping its permissions.
fn replace(path: &Path, text: &str) -> io::Result<()> {
    let path = std::fs::canonicalize(path)?;
    let permissions = std::fs::metadata(&path)?.permissions();
    let new = path.with_extension("sw-mcp-new");
    write_private(&new, text.as_bytes())?;
    let done =
        std::fs::set_permissions(&new, permissions).and_then(|()| std::fs::rename(&new, &path));
    if done.is_err() {
        std::fs::remove_file(&new)?;
    }
    done
}

impl Place {
    pub fn program(&self, agent: Agent) -> Option<Program> {
        let path = self.path.as_deref();
        crate::programs::agent(
            agent.program(),
            path,
            &self.home,
            &self.others,
            Path::is_file,
        )
    }

    fn settings_file(&self, s: Settings) -> Option<PathBuf> {
        let mut files = s.files.iter().map(|f| self.home.join(f));
        files.clone().find(|f| f.exists()).or_else(|| files.next())
    }

    fn listed(&self, s: Settings) -> Result<bool, String> {
        let file = self.settings_file(s).ok_or("it has no settings file")?;
        let why = |e: String| format!("{}: {e}", file.display());
        match read(&file).map_err(|e| why(e.to_string()))? {
            Some(text) => setup_entry::has(&text, s.section, MCP_NAME).map_err(why),
            None => Ok(false),
        }
    }

    fn has_cursor(&self) -> bool {
        self.home.join(".cursor").is_dir()
    }

    pub async fn standing(&self, agent: Agent) -> Standing {
        let program = self.program(agent);
        if program.is_none() && !(agent == Agent::Cursor && self.has_cursor()) {
            return Standing::Missing;
        }
        let there = match (agent.look(), agent.settings(), program) {
            (Some(look), _, Some(p)) => Ok(quiet(&p.file, &look, self).await.is_ok()),
            (_, Some(s), _) => self.listed(s),
            _ => return Standing::Missing,
        };
        match there {
            Ok(true) => Standing::Added,
            Ok(false) => Standing::NotAdded,
            Err(e) => Standing::Unclear(e),
        }
    }

    /// Adds `server` and looks whether it is there: a command that prints its help instead
    /// succeeds too.
    pub async fn add(&self, agent: Agent, server: &[String]) -> Result<(), String> {
        let by_hand = || {
            let entry = agent.entry(server).unwrap_or_default();
            format!("To add it yourself, put this {entry}")
        };
        match (agent.add_args(server), agent.settings()) {
            (Some(args), _) => {
                let program = self.program(agent).ok_or("its command is gone")?;
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                quiet(&program.file, &args, self).await?;
            }
            (None, Some(s)) => {
                let written = self.write(s, server);
                written.map_err(|e| format!("{e}. {}", by_hand()))?;
            }
            (None, None) => return Err("nothing is known to add it with".into()),
        }
        match self.standing(agent).await {
            Standing::Added => Ok(()),
            _ => Err(format!("{} did not take it. {}", agent.label(), by_hand())),
        }
    }

    fn write(&self, s: Settings, server: &[String]) -> Result<(), String> {
        let file = self.settings_file(s).ok_or("it has no settings file")?;
        let why = |e: io::Error| format!("{}: {e}", file.display());
        let before = read(&file).map_err(why)?;
        let entry = setup_entry::stdio(server);
        let text = before.as_deref().unwrap_or_default();
        let after = setup_entry::with(text, s.section, MCP_NAME, &entry)
            .map_err(|e| format!("{} was left as it is: {e}", file.display()))?;
        if before.is_some() {
            return replace(&file, &after).map_err(why);
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(why)?;
        }
        write_private(&file, after.as_bytes()).map_err(why)
    }

    /// Grok Bot's app. It starts servers on a computer of its maker's, not here.
    pub fn has_grok_bot(&self) -> bool {
        let apps = [
            PathBuf::from("/Applications"),
            self.home.join("Applications"),
        ];
        cfg!(target_os = "macos") && apps.iter().any(|d| d.join("Grok Bot.app").is_dir())
    }
}

/// `program args…` as a person can paste it into a shell.
pub fn pasteable(program: &OsStr, args: &[String]) -> String {
    let quoted = |a: &str| match a.contains(' ') {
        true => format!("\"{a}\""),
        false => a.to_owned(),
    };
    let args = args.iter().map(|a| quoted(a));
    let all: Vec<String> = std::iter::once(quoted(&program.to_string_lossy()))
        .chain(args)
        .collect();
    all.join(" ")
}
