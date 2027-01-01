#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a bell takes, what of it is ever shown, and what waits for an agent.

use std::collections::BTreeSet;

use sw_mcp::bell::secret::Secret;
use sw_mcp::bell::waiting::{cursors, waiting};
use sw_mcp::bell::{Bell, body, read_bells};
use sw_mcp::home::{Home, write_private};
use sw_mcp::ipc::{Request, WakeRequest};
use sw_mcp::pad::state::{EventKind, PadLimits, PadState, Received, Sender};

const URL: &str = "https://hooks.example.com/v1/path-5150?t=1";
const KEY: &str = "key-0451";

fn bell(url: &str, key: &str) -> Result<Bell, String> {
    Bell::new(&Secret::new(url), &Secret::new(key))
}

#[test]
fn an_address_is_https_or_this_machine_and_holds_no_password() {
    for (url, host) in [
        (URL, "hooks.example.com"),
        ("https://hooks.example.com:8443/x", "hooks.example.com:8443"),
        ("http://127.0.0.1:9/x", "127.0.0.1:9"),
        ("http://[::1]:9/x", "[::1]:9"),
        ("http://localhost/x", "localhost"),
    ] {
        assert_eq!(bell(url, KEY).unwrap().address.host(), host);
    }
    for (url, why) in [
        ("http://hooks.example.com/path-5150", "https://"),
        ("http://127.0.0.1.example.com/path-5150", "https://"),
        ("http://localhost.example.com/path-5150", "https://"),
        ("ftp://127.0.0.1/path-5150", "https://"),
        ("https://me:path-5150@hooks.example.com/", "password"),
        ("https://path-5150@hooks.example.com/", "password"),
        ("path-5150", "no web address"),
        ("", "no web address"),
    ] {
        let said = bell(url, KEY).unwrap_err();
        assert!(
            said.contains(why) && !said.contains("5150"),
            "{url}: {said}"
        );
    }
}

#[test]
fn a_key_is_given_alone() {
    assert_eq!(bell(URL, " key-0451\r\n").unwrap().key.reveal(), KEY);
    for key in ["", "\n", "Bearer key-0451", "key\n0451", "k\u{e9}y-0451"] {
        let said = bell(URL, key).unwrap_err();
        assert!(!said.contains("0451"), "{said}");
    }
}

#[test]
fn neither_the_key_nor_the_path_is_shown() {
    let b = bell(URL, KEY).unwrap();
    let request = Request::Wake(WakeRequest::Set {
        agent: "bot".into(),
        url: Secret::new(URL),
        key: Secret::new(KEY),
        replace: false,
    });
    let shown = format!("{b:?} {request:?}");
    assert!(
        !shown.contains("0451") && !shown.contains("5150"),
        "{shown}"
    );
    let damaged = format!("{{\"bot\":{{\"url\":\"{URL}\",\"key\":\"{KEY}\",\"{KEY}\":1}}}}");
    let said = read_bells(damaged.as_bytes()).unwrap_err();
    assert!(said.contains("line 1") && !said.contains("0451"), "{said}");
    let kept = serde_json::to_vec(
        &[("bot", &b)]
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>(),
    );
    assert_eq!(read_bells(&kept.unwrap()).unwrap()["bot"], b, "control");
}

#[test]
fn a_signed_out_device_keeps_neither() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("bell-erased");
    let _ = std::fs::remove_dir_all(&dir);
    let home = Home::locate(Some(dir)).unwrap();
    home.ensure_layout().unwrap();
    for file in [home.bells(), home.rings()] {
        write_private(&file, b"{}").unwrap();
    }
    home.erase_device().unwrap();
    assert!(!home.bells().exists() && !home.rings().exists());
}

#[test]
fn a_ring_says_how_many_and_what_to_run_and_nothing_else() {
    let said: serde_json::Value = serde_json::from_str(&body("grok-bot", 2)).unwrap();
    assert_eq!(
        said,
        serde_json::json!({
            "source": "synchronized.work", "agent": "grok-bot", "waiting": 2,
            "do": "read your inbox: sw-mcp pad inbox --as grok-bot ; and your jobs: sw-mcp hand --as grok-bot list",
        })
    );
}

fn note(to: &[&str], exp: u64) -> Received {
    Received {
        project: "p".into(),
        from: Sender {
            id_fp: "x".into(),
            device_cid: 1,
            device: None,
            seal_pk: String::new(),
            kid: None,
            device_kind: None,
        },
        body: "b".into(),
        refs: vec![],
        at: 1,
        exp,
        received_at: 1,
        acked: false,
        confirmed: true,
        for_agents: to.iter().map(|t| (*t).to_owned()).collect(),
        from_agent: None,
        answered_by: None,
    }
}

#[test]
fn what_waits_is_what_is_for_the_agent_by_name() {
    let limits = PadLimits {
        per_sender_per_min: 99,
        pending_max: 99,
    };
    let mut pad = PadState::default();
    let mut add = |id: &str, to: &[&str], exp| pad.note_in(id, note(to, exp), limits).unwrap();
    let own = add("own", &["bot"], 100);
    let both = add("both", &["claude", "bot"], 100);
    add("everyone", &[], 100);
    add("other", &["claude"], 100);
    let ends = add("ends", &["bot"], 50);
    let told = |kind, about| (kind, about, "{}".to_owned());
    let mut cursor = Vec::new();
    for (kind, about, text) in [
        told(EventKind::Offer, "bot"),
        told(EventKind::Handoff, "bot"),
        told(EventKind::Offer, "claude"),
    ] {
        cursor.push(pad.hand_in(kind, ("h", about), text, 100));
    }
    pad.overlap_in("bot", "r", "t", 100);
    let all = |pad: &PadState, now| cursors(waiting(pad, "bot", now));
    let (offer, news) = (cursor[0], cursor[1]);
    assert_eq!(all(&pad, 1), BTreeSet::from([own, both, ends, offer, news]));
    assert_eq!(all(&pad, 60), BTreeSet::from([own, both, offer, news]));
    pad.received.get_mut("own").unwrap().acked = true;
    pad.offer_over("h");
    for e in pad.events.iter_mut().filter(|e| e.cursor == news) {
        e.consumed = true;
    }
    assert_eq!(all(&pad, 60), BTreeSet::from([both]));
}
