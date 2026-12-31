//! Machines on one node, each a home, the shipped daemon and a git checkout.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use citadel_identity::Identity;
use serde_json::{Value, json};
use sw_mcp::home::Home;
use tokio::process::Child;

use super::device::config_text;
use super::mcp::{Mcp, run, sw};
use super::pad_world::home_named;

pub struct Machine {
    pub home: Home,
    pub checkout: PathBuf,
    daemon: Child,
}

/// A checkout of `github.com/acme/hidden-repo` on `branch`.
pub fn checkout(name: &str, branch: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("checkout-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let remote = "git@github.com:acme/hidden-repo.git";
    for args in [
        vec!["init", "-q", "-b", branch],
        vec!["remote", "add", "origin", remote],
    ] {
        let mut git = std::process::Command::new("git");
        let ok = git.arg("-C").arg(&dir).args(&args).status().unwrap();
        assert!(ok.success(), "git {args:?}");
    }
    dir
}

impl Machine {
    /// Signs `identity` in on a new machine called `slug` and starts its daemon.
    pub async fn start(test: &str, slug: &str, who: &Identity, port: u16, branch: &str) -> Self {
        let name = format!("{test}-{slug}");
        let home = home_named(&name, slug, who).await;
        std::fs::write(home.config(), config_text(port, slug)).unwrap();
        let daemon = sw(home.root(), &["daemon"]).spawn().unwrap();
        Self {
            checkout: checkout(&name, branch),
            home,
            daemon,
        }
    }

    /// The machine whose home is already at `root`, against a node on `port`. Fails with the
    /// daemon's own words when it does not take the home.
    pub async fn resume(root: PathBuf, slug: &str, port: u16, branch: &str) -> Self {
        let home = Home::locate(Some(root)).unwrap();
        std::fs::write(home.config(), config_text(port, slug)).unwrap();
        let said = root_sibling(home.root());
        let mut daemon = sw(home.root(), &["daemon"])
            .stderr(std::fs::File::create(&said).unwrap())
            .spawn()
            .unwrap();
        // One that refuses its home ends at once; one that takes it stays.
        while !answers(home.root()).await {
            if let Some(ended) = daemon.try_wait().unwrap() {
                let words = std::fs::read_to_string(&said).unwrap();
                panic!("{slug}: the daemon ended ({ended}):\n{words}");
            }
        }
        Self {
            checkout: checkout(&format!("resumed-{slug}"), branch),
            home,
            daemon,
        }
    }

    pub async fn agent(&self) -> Mcp {
        Mcp::start(self.home.root(), &self.checkout, false).await.0
    }

    pub async fn cli(&self, args: &[&str]) -> (Option<i32>, Value) {
        run(self.home.root(), args).await
    }

    /// The next event of `kind` after `after`, as a waiting session gets it.
    pub async fn woken(&self, agent: Option<&str>, after: u64, kind: &str) -> Value {
        let mut after = after;
        loop {
            let v = self.wait(agent, after, 60).await.expect(kind);
            if v["kind"] == json!(kind) {
                return v;
            }
            after = v["cursor"].as_u64().unwrap();
        }
    }

    pub async fn wait(&self, agent: Option<&str>, after: u64, secs: u64) -> Option<Value> {
        let (after, secs) = (after.to_string(), secs.to_string());
        let mut args = vec!["pad", "wait", "--after", &after, "--timeout-s", &secs];
        if let Some(a) = agent {
            args.extend(["--agent", a]);
        }
        let (code, v) = self.cli(&args).await;
        match code {
            Some(0) => Some(v),
            Some(3) => None,
            other => panic!("pad wait: {other:?} {v}"),
        }
    }

    pub async fn restart(&mut self) {
        self.stop().await;
        self.start_again();
    }

    pub async fn stop(&mut self) {
        self.daemon.kill().await.unwrap();
    }

    pub fn start_again(&mut self) {
        self.daemon = sw(self.home.root(), &["daemon"]).spawn().unwrap();
    }
}

/// Where the daemon of the home at `root` says what goes wrong: beside the home.
fn root_sibling(root: &Path) -> PathBuf {
    root.with_extension("said")
}

/// Whether a daemon runs on the home at `root`.
async fn answers(root: &Path) -> bool {
    run(root, &["gate", "list"]).await.0 == Some(0)
}

pub fn devices(v: &Value) -> usize {
    v["devices"].as_array().map_or(0, Vec::len)
}

/// The work of the agent on `device`, in a `work_*` answer.
pub fn on<'a>(v: &'a Value, device: &str) -> Option<&'a Value> {
    v["others"]
        .as_array()?
        .iter()
        .find(|o| o["device"] == json!(device))
}
