#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `sw-mcp setup`: it does what is missing, says what it did, and does nothing twice. The machine is
//! a stand-in that records what was asked of it; `tests/tmux_sign_in.rs` runs the real one.

mod support;

use support::typed::Typed;
use sw_mcp::setup::{ClaudeCode, Host, Listed, Machines, run};
use sw_mcp::terminal::Terminal;

struct Bench {
    account: Option<String>,
    service: bool,
    service_fails: bool,
    another_build: bool,
    /// Installing the service also starts it.
    starts_now: bool,
    lingers: Option<bool>,
    claude: ClaudeCode,
    /// What the daemon answers, look by look; the last one stays.
    looks: Vec<Machines>,
    did: Vec<&'static str>,
}

fn machines(online: bool, names: &[(&str, bool)]) -> Machines {
    let listed = |(name, this): &(&str, bool)| Listed {
        name: (*name).to_owned(),
        this: *this,
        app: false,
    };
    Machines {
        online,
        devices: names.iter().map(listed).collect(),
    }
}

/// A machine nothing was done on yet.
fn fresh() -> Bench {
    Bench {
        account: None,
        service: false,
        service_fails: false,
        another_build: false,
        starts_now: true,
        lingers: Some(false),
        claude: ClaudeCode::NotAdded,
        looks: vec![
            machines(false, &[]),
            machines(true, &[("build-box", true)]),
            machines(true, &[("build-box", true), ("laptop", false)]),
        ],
        did: vec![],
    }
}

impl Host for Bench {
    fn account(&mut self) -> Option<String> {
        self.account.clone()
    }
    async fn sign_in(&mut self, _: &mut impl Terminal) -> Result<String, String> {
        self.did.push("sign in");
        self.account = Some("3for-j6ft".into());
        Ok("3for-j6ft".into())
    }
    fn service_installed(&mut self) -> Result<bool, String> {
        Ok(self.service)
    }
    async fn runs_another_build(&mut self) -> bool {
        self.another_build
    }
    fn install_service(&mut self) -> Result<bool, String> {
        if self.service_fails {
            return Err("systemctl: not found".into());
        }
        self.did.push("service");
        self.service = true;
        Ok(self.starts_now)
    }
    fn lingers(&mut self) -> Option<bool> {
        self.lingers
    }
    fn linger(&mut self) -> Result<(), String> {
        self.did.push("linger");
        self.lingers = Some(true);
        Ok(())
    }
    fn claude_code(&mut self) -> ClaudeCode {
        self.claude
    }
    fn add_to_claude_code(&mut self) -> Result<(), String> {
        self.did.push("claude");
        self.claude = ClaudeCode::Added;
        Ok(())
    }
    fn claude_command(&self) -> String {
        "claude mcp add ...".into()
    }
    async fn machines(&mut self) -> Result<Machines, String> {
        if self.looks.len() > 1 {
            return Ok(self.looks.remove(0));
        }
        self.looks.first().cloned().ok_or("not running".into())
    }
    async fn pause(&mut self) {}
}

#[tokio::test]
async fn it_does_everything_once_and_lists_the_machines() {
    let mut host = fresh();
    let mut t = Typed::person(&["", "y", "YES"]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["sign in", "service", "linger", "claude"]);
    assert!(t.said.contains("  build-box  (this one)\n  laptop\n"));
    assert!(t.said.contains("Service: installed and running."));
    assert!(t.said.contains("This machine is ready"));

    host.did.clear();
    let mut again = Typed::person(&[]);
    run(&mut again, &mut host, false).await.unwrap();
    assert!(host.did.is_empty(), "nothing is done twice");
    for done in ["done, account 3for", "already set up", "already added"] {
        assert!(again.said.contains(done), "{done}: {}", again.said);
    }
}

#[tokio::test]
async fn a_service_that_starts_at_the_next_login_is_not_called_running() {
    let mut host = Bench {
        starts_now: false,
        ..fresh()
    };
    let mut t = Typed::person(&["", "", ""]);
    run(&mut t, &mut host, false).await.unwrap();
    assert!(t.said.contains("starts at your next login"), "{}", t.said);
    assert!(!t.said.contains("installed and running"));
}

#[tokio::test]
async fn no_is_respected_and_an_unclear_answer_is_asked_again() {
    let mut host = fresh();
    let mut t = Typed::person(&["what?", "n", "no"]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["sign in"]);
    assert!(t.said.contains("Please answer y or n."));
    assert!(t.said.contains("claude mcp add ..."), "how to do it later");
}

#[tokio::test]
async fn without_a_terminal_it_asks_nothing_and_does_nothing() {
    let mut host = fresh();
    let e = run(&mut Typed::default(), &mut host, false).await;
    assert!(e.unwrap_err().contains("not a terminal"));
    assert!(host.did.is_empty());
    let mut t = Typed::default();
    run(&mut t, &mut host, true).await.unwrap();
    assert_eq!(host.did.len(), 4, "--yes accepts every offer");
}

#[tokio::test]
async fn a_step_that_fails_is_named_and_the_others_still_run() {
    let mut host = fresh();
    host.service_fails = true;
    let mut t = Typed::person(&["", "", ""]);
    let e = run(&mut t, &mut host, false).await.unwrap_err();
    assert!(e.contains("the service") && !e.contains("Claude"), "{e}");
    assert_eq!(host.did, ["sign in", "claude"]);
    assert!(t.said.contains("systemctl: not found"));
    assert!(!t.said.contains("This machine is ready"));
}

#[tokio::test]
async fn it_is_not_ready_until_the_node_knows_this_machine() {
    for looks in [
        vec![],
        vec![machines(false, &[("build-box", true)])],
        vec![machines(true, &[("laptop", false)])],
    ] {
        let mut host = Bench { looks, ..fresh() };
        let e = run(&mut Typed::person(&["", "", ""]), &mut host, false).await;
        assert!(e.unwrap_err().contains("reaching synchronized.work"));
    }
}

#[tokio::test]
async fn a_machine_with_no_claude_and_no_linger_question_is_ready_too() {
    let mut host = Bench {
        claude: ClaudeCode::Missing,
        lingers: None,
        ..fresh()
    };
    let mut t = Typed::person(&[""]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["sign in", "service"]);
    assert!(t.said.contains("claude mcp add ..."));
}

#[tokio::test]
async fn after_an_update_the_service_is_restarted_without_a_question() {
    let mut host = Bench {
        account: Some("3for-j6ft".into()),
        service: true,
        another_build: true,
        lingers: Some(true),
        claude: ClaudeCode::Added,
        ..fresh()
    };
    let mut t = Typed::person(&[]);
    run(&mut t, &mut host, false).await.unwrap();
    assert_eq!(host.did, ["service"]);
    assert!(t.said.contains("Service: restarted, to run this version."));
}

/// The app is one of the devices, but no second machine.
#[tokio::test]
async fn the_app_is_listed_as_what_it_is() {
    let mut b = fresh();
    let mut seen = machines(true, &[("build-box", true), ("phone", false)]);
    seen.devices[1].app = true;
    b.looks = vec![seen];
    let mut t = Typed::person(&["n", "n", "n"]);
    run(&mut t, &mut b, false).await.unwrap();
    let said = &t.said;
    assert!(
        said.contains("  build-box  (this one)\n  phone  (the synchronized.work app: gets a copy"),
        "{said}"
    );
    assert!(
        said.contains("Run the same line on your next machine"),
        "{said}"
    );
}
