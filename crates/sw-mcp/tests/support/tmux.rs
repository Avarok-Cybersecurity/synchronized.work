//! A tmux server of the test's own, and terminals attached to it as `ssh` leaves them: a pty, a
//! `TERM`, no DISPLAY.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Tmux {
    name: String,
    dir: PathBuf,
}

/// A terminal attached to the session; everything tmux sends it is in `log`.
pub struct Client {
    child: Child,
    log: PathBuf,
}

impl Client {
    pub fn received(&self) -> String {
        String::from_utf8_lossy(&std::fs::read(&self.log).unwrap_or_default()).into_owned()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn base(program: &str, path: Option<&Path>) -> Command {
    let mut c = Command::new(program);
    c.env_clear().env("TERM", "xterm-256color");
    let inherited = std::env::var("PATH").unwrap();
    let path = path.map_or(inherited.clone(), |p| {
        format!("{}:{inherited}", p.display())
    });
    c.env("PATH", path)
        .env("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22")
        .env("USER", "tester")
        .env("LANG", "C.UTF-8");
    c
}

impl Tmux {
    /// The home directory of what runs in the session `name`.
    pub fn home(name: &str) -> PathBuf {
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tmux-{name}"))
    }

    /// Runs `command` in a detached session of `cols` columns; `first_on_path` holds stand-ins.
    pub fn start(name: &str, cols: u16, command: &str, first_on_path: Option<&Path>) -> Self {
        let dir = Self::home(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let t = Self {
            name: format!("sw-test-{name}-{}", std::process::id()),
            dir,
        };
        let mut c = base("tmux", first_on_path);
        c.env("HOME", &t.dir);
        c.args(["-L", &t.name, "-f", "/dev/null", "new-session", "-d"]);
        c.args(["-x", &cols.to_string(), "-y", "45", command]);
        assert!(c.status().expect("tmux is installed").success());
        // The last screen stays to be read when the command ends.
        t.run(&["set-option", "-g", "remain-on-exit", "on"]);
        t
    }

    pub fn run(&self, args: &[&str]) -> String {
        let out = base("tmux", None)
            .args(["-L", &self.name])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "tmux {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// The rows on the screen, and those scrolled off it.
    pub fn rows(&self) -> String {
        self.run(&["capture-pane", "-p", "-S", "-"])
    }

    /// The same as the lines that were printed, however they wrapped.
    pub fn lines(&self) -> String {
        self.run(&["capture-pane", "-p", "-J", "-S", "-"])
    }

    pub fn type_line(&self, text: &str) {
        self.run(&["send-keys", "-l", text]);
        self.run(&["send-keys", "Enter"]);
    }

    pub fn until(&self, what: &str, seen: impl Fn(&str) -> bool) -> String {
        let end = Instant::now() + Duration::from_secs(90);
        loop {
            let lines = self.lines();
            if seen(&lines) {
                return lines;
            }
            assert!(Instant::now() < end, "never saw {what} in:\n{lines}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn attach(&self, n: u32) -> Client {
        let log = self.dir.join(format!("client-{n}.log"));
        let child = base("script", None)
            .args(["-q", "-f", "-c"])
            .arg(format!("tmux -L {} attach", self.name))
            .arg(&log)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let client = Client { child, log };
        let end = Instant::now() + Duration::from_secs(20);
        while self.clients() == 0 {
            assert!(Instant::now() < end, "no client: {}", client.received());
            std::thread::sleep(Duration::from_millis(100));
        }
        client
    }

    pub fn clients(&self) -> usize {
        self.run(&["list-clients"]).lines().count()
    }
}

impl Drop for Tmux {
    fn drop(&mut self) {
        let _ = base("tmux", None)
            .args(["-L", &self.name, "kill-server"])
            .status();
    }
}
