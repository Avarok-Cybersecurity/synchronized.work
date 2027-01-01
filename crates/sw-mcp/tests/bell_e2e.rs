#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The shipped daemon wakes an agent that does not listen, by a request to a web server of the
//! agent's; and leaves one alone that does.

mod support;

use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use support::hands::{job, sees, session, stands};
use support::hook::Hook;
use support::mcp::sw;
use support::pad_world::{MemStore, person, start_node};
use support::world::Machine;
use sw_mcp::ipc::{Listener as _, Reply, Transport as _};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

const KEY: &str = "key-0451";
const TEXT: &str = "the quarterly numbers are wrong";
/// Longer than the grace before a ring.
const LONGER: Duration = Duration::from_secs(15);

async fn machine(test: &str) -> Machine {
    let (port, _core) = start_node(MemStore::default());
    let m = Machine::start(test, "mac", &person(0xB2).0, port, "main").await;
    sees(&m, 1).await;
    m
}

/// `sw-mcp wake set <agent> --url <url> <more>` with `key` piped into it: whether it worked, and
/// all it said.
async fn set(m: &Machine, agent: &str, url: &str, more: &[&str], key: &str) -> (bool, String) {
    let args = [&["wake", "set", agent, "--url", url], more].concat();
    let mut child = sw(m.home.root(), &args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // One that refuses the address first does not read the key.
    let _ = stdin.write_all(format!("{key}\n").as_bytes()).await;
    drop(stdin);
    let out = child.wait_with_output().await.unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert!(!said.contains("0451") && !said.contains("5150"), "{said}");
    (out.status.success(), said)
}

async fn post(m: &Machine, to: &str) -> Value {
    let args = ["pad", "post", TEXT, "--to", to, "--as", "claude"];
    let (code, v) = m.cli(&args).await;
    assert_eq!(code, Some(0), "{v}");
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn a_note_wakes_an_agent_nobody_runs_once_and_one_that_listens_not_at_all() {
    let mut m = machine("bell-note").await;
    let hook = Hook::start("200 OK").await;
    let unknown = post(&m, "mac/later").await["then"].to_string();
    assert!(unknown.contains("sw-mcp wake set later --url"), "{unknown}");
    for agent in ["bot", "listener", "reader"] {
        let url = hook.url(&format!("path-5150-{agent}"));
        let (ok, said) = set(&m, agent, &url, &[], KEY).await;
        assert!(ok, "{said}");
    }
    let follow = ["pad", "follow", "--as", "listener", "--after", "0"];
    let mut follow = sw(m.home.root(), &follow);
    let mut follow = follow.stdout(Stdio::piped()).spawn().unwrap();
    let mut heard = BufReader::new(follow.stdout.take().unwrap()).lines();
    tokio::time::sleep(Duration::from_secs(1)).await;

    let then = post(&m, "mac/bot").await["then"].to_string();
    assert!(then.contains("This device wakes bot"), "{then}");
    let then = post(&m, "mac/listener").await["then"].to_string();
    assert!(then.contains("is shown the note"), "{then}");
    post(&m, "mac/bot").await;
    post(&m, "mac/reader").await;
    m.cli(&["pad", "inbox", "--as", "reader"]).await;
    let line = tokio::time::timeout(LONGER, heard.next_line()).await;
    assert!(line.unwrap().unwrap().unwrap().contains(TEXT));

    let asked = hook.wait_for("path-5150-bot", 20).await;
    let head = asked.head.to_ascii_lowercase();
    assert!(
        head.contains("\r\nauthorization: bearer key-0451\r\n"),
        "{head}"
    );
    assert!(
        head.contains("\r\ncontent-type: application/json\r\n"),
        "{head}"
    );
    let body: Value = serde_json::from_str(&asked.body).unwrap();
    assert_eq!(
        (&body["agent"], &body["waiting"]),
        (&json!("bot"), &json!(2))
    );
    for private in ["quarterly", "claude", "mac", "0451"] {
        assert!(!asked.body.contains(private), "{private}: {}", asked.body);
    }
    // A daemon that starts again knows for what it rang.
    m.restart().await;
    tokio::time::sleep(LONGER + Duration::from_secs(5)).await;
    assert_eq!(hook.asked("path-5150-bot").len(), 1);
    assert_eq!(hook.asked("path-5150-listener").len(), 0);
    assert_eq!(hook.asked("path-5150-reader").len(), 0, "it has looked");

    let (_, list) = m.cli(&["wake", "list"]).await;
    let bot = &list["wakes"][0];
    assert_eq!(bot["last_result"], json!("the agent was started"), "{list}");
    assert_eq!(bot["host"], json!(format!("127.0.0.1:{}", hook.port)));
    assert!(list["wakes"][1]["last_ring"].is_null(), "{list}");
    let log = std::fs::read_to_string(m.home.log_file()).unwrap();
    assert!(log.contains("rang for bot"), "control: {log}");
    for text in [log, list.to_string()] {
        assert!(!text.contains("0451") && !text.contains("5150"), "{text}");
    }
    #[cfg(unix)]
    for file in [m.home.bells(), m.home.rings()] {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_rings_too_and_a_refusal_is_told_to_whoever_writes_next() {
    let m = machine("bell-job").await;
    let hook = Hook::start("401 Unauthorized").await;
    assert!(set(&m, "bot", &hook.url("path-5150"), &[], KEY).await.0);
    let mut claude = session(&m, "claude").await;
    let made = claude.tool("handoff_offer", job("mac/bot")).await.unwrap();
    let then = made["then"].as_str().unwrap();
    assert!(then.contains("This device wakes bot"), "{then}");
    stands(&m, made["hand"].as_str().unwrap(), "offered").await;
    let asked = hook.wait_for("path-5150", 20).await;
    assert!(asked.body.contains("\"waiting\":1") && !asked.body.contains("tests"));
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (_, list) = m.cli(&["wake", "list"]).await;
    let last = list["wakes"][0]["last_result"].as_str().unwrap();
    assert!(last.contains("HTTP 401"), "{last}");
    let then = post(&m, "mac/bot").await["then"].to_string();
    assert!(then.contains("HTTP 401"), "{then}");
    let (code, soon) = m.cli(&["wake", "test", "bot"]).await;
    assert!(
        code == Some(1) && soon.to_string().contains("a moment ago"),
        "{soon}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bell_is_set_once_tested_replaced_on_purpose_and_removed() {
    let m = machine("bell-set").await;
    let hook = Hook::start("302 Found").await;
    let url = hook.url("path-5150");
    for (url, key, why) in [
        ("http://example.com/path-5150", KEY, "https://"),
        ("https://u:path-5150@example.com/", KEY, "password"),
        (&url, "Bearer key-0451", "give the key alone"),
        (&url, "", "empty"),
    ] {
        let (ok, said) = set(&m, "bot", url, &[], key).await;
        assert!(!ok && said.contains(why), "{url}: {said}");
    }
    assert_eq!(m.cli(&["wake", "list"]).await.1, json!({ "wakes": [] }));
    assert!(set(&m, "bot", &url, &[], KEY).await.0);
    let (ok, said) = set(&m, "bot", &hook.url("other-5150"), &[], KEY).await;
    assert!(!ok && said.contains("--replace"), "{said}");
    let (code, said) = m.cli(&["wake", "test", "bot"]).await;
    let said = said.to_string();
    assert!(code == Some(1) && said.contains("redirects"), "{said}");
    assert_eq!(hook.asked("path-5150").len(), 1, "the first address stayed");
    assert_eq!(hook.asked("elsewhere").len(), 0, "no redirect is followed");

    let good = Hook::start("200 OK").await;
    let url = good.url("new-5150");
    assert!(set(&m, "bot2", &url, &["--replace"], KEY).await.0);
    let (code, said) = m.cli(&["wake", "test", "bot2"]).await;
    assert_eq!(
        (code, &said["result"]),
        (Some(0), &json!("the agent was started"))
    );
    let (ok, said) = set(&m, "bot", &url, &["--replace"], KEY).await;
    assert!(ok && said.contains("\"replaced\":true"), "{said}");
    for agent in ["bot", "bot2"] {
        assert_eq!(m.cli(&["wake", "remove", agent]).await.0, Some(0));
    }
    let kept = std::fs::read_to_string(m.home.bells()).unwrap();
    assert_eq!(kept, "{}", "no key stays");
    let (code, said) = m.cli(&["wake", "test", "bot"]).await;
    assert!(
        code == Some(1) && said.to_string().contains("no address"),
        "{said}"
    );
}

/// The daemon stops while the agent's server has the request but has not answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_stops_while_it_rings_does_not_ring_again() {
    let mut m = machine("bell-stops").await;
    let hook = Hook::silent().await;
    assert!(set(&m, "bot", &hook.url("path-5150"), &[], KEY).await.0);
    post(&m, "mac/bot").await;
    hook.wait_for("path-5150", 20).await;
    m.restart().await;
    tokio::time::sleep(LONGER + Duration::from_secs(5)).await;
    assert_eq!(hook.asked("path-5150").len(), 1);
    let (_, list) = m.cli(&["wake", "list"]).await;
    let bot = &list["wakes"][0];
    let last = bot["last_result"].as_str().unwrap();
    assert!(last.contains("not known"), "{list}");
    assert_eq!(bot["waiting"], json!(1), "{list}");
}

/// An older daemon answers every request it does not know the same way.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_is_named_as_the_reason() {
    let mut m = machine("bell-older").await;
    m.stop().await;
    let mut listener = m.home.ipc().bind().unwrap();
    tokio::spawn(async move {
        while let Ok(mut stream) = listener.accept().await {
            let mut line = String::new();
            BufReader::new(&mut stream)
                .read_line(&mut line)
                .await
                .unwrap();
            let said = Reply::Error("not a request: unknown variant `wake`".into());
            let said = serde_json::to_string(&said).unwrap() + "\n";
            stream.write_all(said.as_bytes()).await.unwrap();
        }
    });
    let (code, said) = m.cli(&["wake", "list"]).await;
    let said = said.to_string();
    assert!(code == Some(1) && said.contains("older version"), "{said}");
}
