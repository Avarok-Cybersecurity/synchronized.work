#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design
#![cfg(target_os = "linux")]

//! Signing in and setting up inside a real tmux, as a person over SSH on a machine with no screen
//! does. Run with `--ignored` where tmux and util-linux's `script` are installed (ci.yml does).

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use data_encoding::BASE64;
use support::device::config_text;
use support::pad_world::{MemStore, home_named, person, start_node};
use support::stand_ins::only_stand_ins;
use support::tmux::Tmux;
use sw_mcp::cli_sign_in::{Attempts, run};
use sw_mcp::setup_agents_host::Place;
use sw_mcp::signin::{self, AcceptedAssertion, PendingSignIn, SignInError, SignInLink, SignedIn};
use sw_mcp::terminal::Stdio;

const BIN: &str = env!("CARGO_BIN_EXE_sw-mcp");

fn home(name: &str) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), config_text(9, "build-box")).unwrap();
    dir.to_string_lossy().into_owned()
}

fn link_in(lines: &str) -> String {
    let start = |l: &&str| l.starts_with("https://work.avarok.net/s#");
    lines.lines().rfind(start).expect(lines).trim_end().into()
}

#[test]
#[ignore = "needs tmux"]
fn the_released_command_survives_slips_narrow_panes_and_a_lost_connection() {
    let home = home("home-sign-in");
    let t = Tmux::start("sign-in", 80, &format!("{BIN} --home {home} sign-in"), None);
    let lines = t.until("the prompt", |l| l.trim_end().ends_with("Code:"));
    let link = link_in(&lines);
    assert!(
        t.rows().lines().any(|r| r.trim_end() == link),
        "on one row of 80 columns:\n{}",
        t.rows()
    );

    // With nobody attached, there is no clipboard to promise.
    t.type_line("c");
    t.until("why it cannot copy", |l| {
        l.contains("Cannot copy it from here")
    });
    let client = t.attach(1);
    t.type_line("c");
    t.until("what it did", |l| {
        l.contains("Sent it to your terminal's clipboard")
    });
    let sent = BASE64.encode(link.as_bytes());
    t.until("the terminal to get it", |_| {
        client.received().contains(&sent)
    });

    t.type_line("K7QM-2XRO");
    t.until("the slip", |l| l.contains("0 is a zero"));

    // The connection drops, and the person comes back in a narrower window.
    drop(client);
    t.until("the client to go", |_| t.clients() == 0);
    t.run(&["resize-window", "-x", "50", "-y", "45"]);
    let _back = t.attach(2);
    t.type_line("");
    let narrow = t.until("the link again", |l| l.matches("/s#").count() >= 2);
    assert_eq!(
        link_in(&narrow),
        link,
        "the same link, copied across its wrap"
    );
    assert!(
        !t.rows().lines().any(|r| r.trim_end() == link),
        "control: it wraps"
    );
    t.type_line("\u{1b}[200~k7qm-2x\u{1b}[201~");
    t.until("still asking", |l| l.contains("eight letters and digits"));
}

/// What the test below runs in tmux: production's loop and terminal, and a script for the issuer,
/// whose real one takes no test accounts.
struct Issuer(Vec<Result<(), &'static str>>, u8);

impl Attempts for Issuer {
    fn start(&mut self) -> (PendingSignIn, SignInLink) {
        self.1 += 1;
        signin::start([self.1; 32], "work.avarok.net", "build-box")
    }
    async fn complete(&mut self, _: &PendingSignIn, code: &str) -> Result<SignedIn, SignInError> {
        signin::normalize_code(code).map_err(SignInError::Code)?;
        self.0.remove(0).map_err(|reason| SignInError::Refused {
            status: 400,
            reason: reason.into(),
        })?;
        let accepted = AcceptedAssertion {
            blob: vec![],
            identity_pk: vec![],
            device: "build-box#k".into(),
            exp_s: 1,
        };
        Ok(SignedIn {
            accepted,
            daemon: Err("not running".into()),
        })
    }
}

#[tokio::test]
#[ignore = "run by the next test, inside tmux"]
async fn scripted_sign_in() {
    if std::env::var_os("TMUX").is_none() {
        return;
    }
    let mut issuer = Issuer(vec![Err("unknown_code"), Err("code_expired"), Ok(())], 0);
    let mut t = Stdio { to_stderr: false };
    run(&mut t, &mut issuer).await.unwrap();
    println!("SIGNED IN");
}

#[test]
#[ignore = "needs tmux"]
fn an_expired_code_brings_a_fresh_link_and_a_pasted_code_works() {
    let me = std::env::current_exe().unwrap();
    let command = format!(
        "{} --ignored --exact scripted_sign_in --nocapture",
        me.display()
    );
    let t = Tmux::start("expired", 64, &command, None);
    let asks = |n: usize| move |l: &str| l.matches("Code:").count() == n;
    let first = link_in(&t.until("the prompt", asks(1)));
    t.type_line("K7QM-2XRA");
    let lines = t.until("the question again", asks(2));
    assert_eq!(link_in(&lines), first, "a typo keeps the link");
    t.type_line("K7QM-2XRB");
    let lines = t.until("a fresh link", asks(3));
    assert!(lines.contains("That code has expired"));
    assert_ne!(link_in(&lines), first);
    // As a paste arrives, in one piece.
    t.run(&["set-buffer", "k7qm 2xrc"]);
    t.run(&["paste-buffer"]);
    t.run(&["send-keys", "Enter"]);
    t.until("the end", |l| l.contains("SIGNED IN"));
}

/// A stand-in command that notes how it was called, justified: the runner's own service manager and
/// Claude Code are not the test's to change.
fn stand_in(dir: &Path, name: &str, script: &str) {
    let path = dir.join(name);
    let log = dir.join("calls");
    let text = format!(
        "#!/bin/sh\necho \"{name} $*\" >> {}\n{script}\n",
        log.display()
    );
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs tmux"]
async fn setup_finishes_a_signed_in_machine_and_does_nothing_the_second_time() {
    let (port, _core) = start_node(MemStore::default());
    let (me, _) = person(0xA4);
    let home = home_named("tmux-setup", "build-box", &me).await;
    std::fs::write(home.config(), config_text(port, "build-box")).unwrap();
    let root = home.root().display().to_string();
    let bin = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tmux-setup-bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin).unwrap();
    let up = bin.join("up");
    let up = up.display();
    // `restart` starts the daemon as systemd would, outside the terminal's session; `status` fails until then.
    stand_in(
        &bin,
        "systemctl",
        &format!(
            "case \"$*\" in *restart*) setsid {BIN} --home {root} daemon >/dev/null 2>&1 & echo $! > {up};; *status*) test -e {up};; esac"
        ),
    );
    stand_in(
        &bin,
        "loginctl",
        &format!(
            "case \"$*\" in *show-user*) test -e {up}.linger && echo yes || echo no;; *) touch {up}.linger;; esac"
        ),
    );
    stand_in(
        &bin,
        "claude",
        &format!("case \"$*\" in 'mcp get '*) test -e {up}.claude;; *) touch {up}.claude;; esac"),
    );
    let command = format!("{BIN} --home {root} setup");
    let inherited = std::env::var("PATH").unwrap();
    let place = Place {
        home: Tmux::home("setup"),
        path: Some(format!("{}:{inherited}", bin.display()).into()),
        others: sw_mcp::programs::for_everyone(),
    };
    only_stand_ins(&place, &bin);
    let screen = {
        let t = Tmux::start("setup", 80, &command, Some(&bin));
        for question in [
            "at every login?",
            "Keep it running",
            "to all your sessions?",
        ] {
            t.until(question, |l| {
                l.trim_end().ends_with("[Y/n]") && l.contains(question)
            });
            t.run(&["send-keys", "Enter"]);
        }
        t.until("the end", |l| l.contains("This machine is ready"))
    };
    println!("{screen}");
    assert!(screen.contains("  build-box  (this one)"));
    let calls = std::fs::read_to_string(bin.join("calls")).unwrap();
    let add = format!(
        "claude mcp add --scope user synchronized-work -- {BIN} --home {root} serve --channel"
    );
    assert!(calls.contains(&add), "{calls}");
    assert!(calls.contains("loginctl enable-linger"));

    std::fs::remove_file(bin.join("calls")).unwrap();
    let again = {
        let t = Tmux::start("setup-again", 80, &command, Some(&bin));
        t.until("the end", |l| l.contains("This machine is ready"))
    };
    assert!(!again.contains("[Y/n]"), "{again}");
    let calls = std::fs::read_to_string(bin.join("calls")).unwrap();
    assert!(
        !calls.contains("mcp add") && !calls.contains("enable"),
        "{calls}"
    );
    let pid = std::fs::read_to_string(bin.join("up")).unwrap();
    let _ = std::process::Command::new("kill").arg(pid.trim()).status();
}
