#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design
#![cfg(unix)]

//! The agents `sw-mcp setup` finds and adds itself to, in a home of the test's own. Each agent's
//! command is a stand-in that does what the real one was seen to do, justified: the runner's own
//! agents are not the test's to change.

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::stand_ins::only_stand_ins;
use sw_mcp::setup_agents::{Agent, Standing};
use sw_mcp::setup_agents_host::Place;

struct Bench {
    dir: PathBuf,
    at: Place,
}

impl Bench {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("found-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let place = Place {
            home: dir.join("home"),
            path: Some(dir.join("bin").into()),
            // None: the runner's own agents are never started.
            others: vec![],
        };
        Self { dir, at: place }
    }

    fn place(&self) -> &Place {
        only_stand_ins(&self.at, &self.dir);
        &self.at
    }

    fn has(&self, program: &str, script: &str) {
        let file = self.dir.join("bin").join(program);
        let log = self.dir.join("calls");
        let text = format!(
            "#!/bin/sh\nPATH=/usr/bin:/bin\ncd {}\necho \"{program} $*\" >> {}\n{script}\n",
            self.at.home.display(),
            log.display()
        );
        std::fs::write(&file, text).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.join("calls")).unwrap_or_default()
    }

    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.at.home.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

fn server(agent: Agent) -> Vec<String> {
    agent.server(&["/opt/a b/sw-mcp".into(), "--home".into(), "/h".into()])
}

#[tokio::test]
async fn each_agent_is_added_by_its_own_command_once() {
    let b = Bench::new("commands");
    for a in Agent::ALL {
        assert_eq!(b.place().standing(a).await, Standing::Missing, "{a:?}");
    }
    let get = "case \"$*\" in 'mcp get '*) test -e added.$(basename $0);; *) touch added.$(basename $0);; esac";
    b.has("claude", get);
    b.has("codex", get);
    b.has("gemini", "mkdir -p .gemini; echo '{ /* mine */ \"mcpServers\": {\"synchronized-work\": {}}, }' > .gemini/settings.json");
    b.has("opencode", "mkdir -p .config/opencode; echo '{\"mcp\": {\"synchronized-work\": {}}}' > .config/opencode/opencode.jsonc");
    for a in [
        Agent::ClaudeCode,
        Agent::OpenCode,
        Agent::Codex,
        Agent::Gemini,
    ] {
        assert_eq!(b.place().standing(a).await, Standing::NotAdded, "{a:?}");
        b.place().add(a, &server(a)).await.unwrap();
        assert_eq!(b.place().standing(a).await, Standing::Added, "{a:?}");
    }
    let calls = b.calls();
    let adds: Vec<&str> = calls.lines().filter(|l| l.contains(" add ")).collect();
    let run = "/opt/a b/sw-mcp";
    assert_eq!(
        adds,
        [
            format!(
                "claude mcp add --scope user synchronized-work -- {run} --home /h serve --channel"
            ),
            format!("opencode mcp add synchronized-work -- {run} --home /h serve"),
            format!("codex mcp add synchronized-work -- {run} --home /h serve"),
            format!("gemini mcp add --scope user synchronized-work {run} -- --home /h serve"),
        ]
    );
}

/// An OpenCode from before `mcp add <name> -- …` prints its help and succeeds.
#[tokio::test]
async fn a_command_that_added_nothing_is_not_believed() {
    let b = Bench::new("old");
    b.has("opencode", "echo usage");
    let e = b
        .place()
        .add(Agent::OpenCode, &server(Agent::OpenCode))
        .await
        .unwrap_err();
    assert!(e.contains("OpenCode did not take it"), "{e}");
    let entry = r#"in ~/.config/opencode/opencode.json: {"mcp":{"synchronized-work":{"command":["/opt/a b/sw-mcp","--home","/h","serve"],"type":"local"}}}"#;
    assert!(e.contains(entry), "{e}");
    b.has("codex", "echo broken >&2; exit 1");
    let e = b
        .place()
        .add(Agent::Codex, &server(Agent::Codex))
        .await
        .unwrap_err();
    assert_eq!(e, "broken");
}

#[tokio::test]
async fn cursors_file_is_added_to_and_keeps_its_permissions_and_its_link() {
    let b = Bench::new("cursor");
    let theirs = "{\n  \"mcpServers\": {\n    \"mine\": {\"command\": \"x\"}\n  }\n}\n";
    let real = b.write("dotfiles/mcp.json", theirs);
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::create_dir_all(b.at.home.join(".cursor")).unwrap();
    let link = b.at.home.join(".cursor/mcp.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(b.place().standing(Agent::Cursor).await, Standing::NotAdded);
    b.place()
        .add(Agent::Cursor, &server(Agent::Cursor))
        .await
        .unwrap();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&real).unwrap()).unwrap();
    assert_eq!(v["mcpServers"]["mine"], json!({"command": "x"}));
    let ours =
        json!({"type": "stdio", "command": "/opt/a b/sw-mcp", "args": ["--home", "/h", "serve"]});
    assert_eq!(v["mcpServers"]["synchronized-work"], ours);
    let mode = std::fs::metadata(&real).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(
        std::fs::read_dir(real.parent().unwrap()).unwrap().count(),
        1
    );
}

#[tokio::test]
async fn cursor_without_a_file_gets_one_that_is_its_owners_alone() {
    let b = Bench::new("cursor-new");
    b.has("cursor", "");
    b.place()
        .add(Agent::Cursor, &server(Agent::Cursor))
        .await
        .unwrap();
    let file = b.at.home.join(".cursor/mcp.json");
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert_eq!(b.place().standing(Agent::Cursor).await, Standing::Added);
    assert_eq!(b.calls(), "", "its command is not started");
}

#[tokio::test]
async fn settings_that_cannot_be_read_are_left_alone() {
    let b = Bench::new("unreadable");
    let texts = ["{ \"mcpServers\": {}, // mine\n}", "not json", "\u{feff}{}"];
    for text in texts {
        let file = b.write(".cursor/mcp.json", text);
        let e = b
            .place()
            .add(Agent::Cursor, &server(Agent::Cursor))
            .await
            .unwrap_err();
        assert!(e.contains("was left as it is"), "{e}");
        assert!(e.contains("in ~/.cursor/mcp.json: {"), "{e}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
    let file = b.write(".cursor/mcp.json", "{}");
    std::fs::write(&file, [0xff, 0xfe]).unwrap();
    let standing = b.place().standing(Agent::Cursor).await;
    assert!(
        matches!(&standing, Standing::Unclear(e) if e.contains("mcp.json")),
        "{standing:?}"
    );
    assert!(
        b.place()
            .add(Agent::Cursor, &server(Agent::Cursor))
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0xfe]);
}

#[tokio::test]
async fn an_agent_is_started_with_the_home_and_path_it_was_looked_for_in() {
    let b = Bench::new("env");
    b.has("codex", "");
    let codex = b.dir.join("bin/codex");
    let seen = b.dir.join("seen");
    let script = format!("#!/bin/sh\necho \"$HOME $PATH\" > {}\n", seen.display());
    std::fs::write(&codex, script).unwrap();
    b.place().standing(Agent::Codex).await;
    let own = format!("{} {}\n", b.at.home.display(), b.dir.join("bin").display());
    assert_eq!(std::fs::read_to_string(seen).unwrap(), own);
}

#[test]
#[should_panic(expected = "a real agent would be started")]
fn the_guard_stops_a_test_that_would_start_a_real_agent() {
    let mut b = Bench::new("guard");
    let theirs = b.dir.join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("opencode"), "").unwrap();
    b.at.others = vec![theirs];
    b.dir = b.dir.join("bin");
    b.place();
}
