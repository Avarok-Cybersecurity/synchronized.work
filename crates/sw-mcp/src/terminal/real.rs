//! The process's own terminal.

use std::io::{BufRead as _, IsTerminal as _, Write as _};
use std::process::{Command, Stdio as Pipe};

use crate::bell::secret::Secret;

use super::{Around, Multiplexer, Route, Terminal, osc52, route, tmux_passthrough};

/// Standard input, and standard output or (when a command keeps that for its answer) error.
#[derive(Debug, Clone, Copy)]
pub struct Stdio {
    pub to_stderr: bool,
}

const SELECT_IT: &str = "Select the link above with the mouse instead.";

impl Stdio {
    fn write(self, text: &str) -> std::io::Result<()> {
        if self.to_stderr {
            let mut out = std::io::stderr().lock();
            out.write_all(text.as_bytes())?;
            out.flush()
        } else {
            let mut out = std::io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()
        }
    }

    /// Asks a person for something that must not appear on the screen.
    pub fn ask_hidden(self, prompt: &str) -> Result<Secret, String> {
        self.write(prompt).map_err(|e| e.to_string())?;
        let typed = rpassword::read_password().map(Secret::from);
        typed.map_err(|e| format!("could not read it without showing it: {e}"))
    }
}

impl Terminal for Stdio {
    fn interactive(&self) -> bool {
        let out = if self.to_stderr {
            std::io::stderr().is_terminal()
        } else {
            std::io::stdout().is_terminal()
        };
        out && std::io::stdin().is_terminal()
    }

    fn say(&mut self, line: &str) {
        // A reader that went away (`| head`) is not this command's failure.
        let _ = self.write(&format!("{line}\n"));
    }

    fn ask(&mut self, prompt: &str) -> Result<Option<String>, String> {
        self.write(prompt).map_err(|e| e.to_string())?;
        let mut line = String::new();
        let n = std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        Ok((n > 0).then_some(line))
    }

    fn copy(&mut self, text: &str) -> String {
        const SENT: &str = "Sent it to your terminal's clipboard. If pasting gives something else, your terminal did not take it: select the link above with the mouse instead.";
        let sent = match route(&around()) {
            Route::No(why) => return format!("Cannot copy it from here: {why}. {SELECT_IT}"),
            Route::Pbcopy => pipe("pbcopy", &[], text).map(|()| "Copied to this Mac's clipboard."),
            Route::TmuxBuffer => pipe("tmux", &["load-buffer", "-w", "-"], text).map(|()| SENT),
            Route::TmuxPassthrough => self
                .write(&tmux_passthrough(&osc52(text)))
                .map(|()| SENT)
                .map_err(|e| e.to_string()),
            Route::Osc52 => self
                .write(&osc52(text))
                .map(|()| SENT)
                .map_err(|e| e.to_string()),
        };
        match sent {
            Ok(said) => said.into(),
            Err(e) => format!("Could not copy it ({e}). {SELECT_IT}"),
        }
    }
}

fn pipe(program: &str, args: &[&str], input: &str) -> Result<(), String> {
    let run = || -> std::io::Result<bool> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Pipe::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input.as_bytes())?;
        }
        Ok(child.wait()?.success())
    };
    match run() {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{program} failed")),
        Err(e) => Err(format!("{program}: {e}")),
    }
}

fn around() -> Around {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let multiplexer = if set("TMUX") {
        Multiplexer::Tmux {
            version: version_of(&tmux(&["-V"])),
            features: tmux(&["display-message", "-p", "#{client_termfeatures}"]),
        }
    } else if set("STY") {
        Multiplexer::Screen
    } else {
        Multiplexer::None
    };
    Around {
        term: var("TERM"),
        term_program: var("TERM_PROGRAM"),
        multiplexer,
        ssh: set("SSH_CONNECTION") || set("SSH_TTY"),
        macos: cfg!(target_os = "macos"),
    }
}

/// What tmux answers, or nothing when it does not run.
fn tmux(args: &[&str]) -> String {
    Command::new("tmux")
        .args(args)
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// `tmux 3.4`, `tmux 3.3a`, `tmux next-3.5`.
fn version_of(text: &str) -> (u32, u32) {
    let digits = text.trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut parts = digits.split(|c: char| !c.is_ascii_digit());
    let mut number = || parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    (number(), number())
}
