#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What earlier releases stored is read by this one: the node's records and accounts, and the
//! `~/.synchronized` of one person's two machines, each as the release named by its folder under
//! `fixtures/stored-state/` left them. Both machines are signed in under the account they had,
//! nobody signs in again, and a note goes both ways.
//!
//! `SW_RECORD_STATE=<new folder> cargo test -p sw-mcp --test stored_state -- --ignored` records
//! this build's. Every key in it is a published test one or was made for the recording.

mod support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::pad_world::{MemStore, person, start_node_on, vars};
use support::sqlite_host::accounts_at;
use support::world::{Machine, devices};
use sw_mcp::home::write_private;

const ACCOUNTS: &str = "accounts.sqlite";
const RECORDS: &str = "records.json";
const EXPECTED: &str = "expected.json";
/// An account keeps the address it was registered at and is signed in to there, so the node is
/// where it was. Below every system's range for free ports, which the other tests listen on.
const PORT: u16 = 18_791;
const MACHINES: [&str; 2] = ["mac", "linux"];
/// What a machine writes for its owner alone (`home::write_private`), and refuses to read when
/// others could. Git keeps no such mode, so a checkout of the fixture has lost it.
const PRIVATE: [&str; 3] = ["keys", "pad.json", "hands.json"];
/// Left behind in a home by a daemon that ran; no state.
const NOT_STATE: [&str; 2] = ["log", "config.toml"];

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (kind, name) = (entry.file_type().unwrap(), entry.file_name());
        if NOT_STATE.iter().any(|n| name == *n) {
            continue;
        }
        if kind.is_dir() {
            copy(&entry.path(), &to.join(name));
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(name)).unwrap();
        }
    }
}

/// A recorded machine at `home`, its private files private again.
fn restore(recorded: &Path, home: &Path) {
    copy(recorded, home);
    let mut left: Vec<PathBuf> = PRIVATE.iter().map(|name| home.join(name)).collect();
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
        } else if path.exists() {
            write_private(&path, &std::fs::read(&path).unwrap()).unwrap();
        }
    }
}

fn save_records(store: &MemStore, to: &Path) {
    let records: serde_json::Map<String, Value> =
        store.0.lock().unwrap().iter().map(record).collect();
    std::fs::write(to, serde_json::to_vec_pretty(&records).unwrap()).unwrap();
}

fn record((key, value): (&String, &Vec<u8>)) -> (String, Value) {
    (key.clone(), json!(data_encoding::BASE64.encode(value)))
}

fn load_records(from: &Path) -> MemStore {
    let records: serde_json::Map<String, Value> =
        serde_json::from_slice(&std::fs::read(from).unwrap()).unwrap();
    let store = MemStore::default();
    for (key, value) in records {
        let bytes = data_encoding::BASE64.decode(value.as_str().unwrap().as_bytes());
        store.0.lock().unwrap().insert(key, bytes.unwrap());
    }
    store
}

async fn who(machine: &Machine) -> Value {
    let mut agent = machine.agent().await;
    let known = |v: &Value| v["device_cid"].is_u64();
    let v = agent.tool_until("whoami", json!({}), known).await;
    json!({ "signed_in": v["signed_in"], "device": v["device"], "device_cid": v["device_cid"] })
}

/// `from` leaves a note for `to`, which is woken by it.
async fn note(from: &Machine, to: &Machine, slug: &str, after: u64, words: &str) -> u64 {
    let mut agent = from.agent().await;
    agent
        .tool_until("device_list", json!({}), |v| devices(v) == MACHINES.len())
        .await;
    let sent = agent
        .tool("scratchpad_post", json!({ "body": words, "to": [slug] }))
        .await
        .unwrap();
    let mut after = after;
    loop {
        let got = to.woken(None, after, "note").await;
        after = got["cursor"].as_u64().unwrap();
        if got["note_id"] == sent["note_id"] {
            assert_eq!(got["body"], json!(words));
            return after;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "records a fixture: SW_RECORD_STATE names the new folder"]
async fn record_what_this_build_stores() {
    let to = PathBuf::from(std::env::var("SW_RECORD_STATE").expect("SW_RECORD_STATE"));
    std::fs::create_dir(&to).unwrap();
    let store = MemStore::default();
    let accounts = accounts_at(&to.join(ACCOUNTS));
    let (port, _core) = start_node_on(store.clone(), vars::complete(), accounts, PORT);
    let (me, _) = person(0xA4);
    let mut mac = Machine::start("record", MACHINES[0], &me, port, "main").await;
    let mut linux = Machine::start("record", MACHINES[1], &me, port, "main").await;
    note(&mac, &linux, MACHINES[1], 0, "from the mac").await;
    note(&linux, &mac, MACHINES[0], 0, "from linux").await;
    let expected = json!({ "mac": who(&mac).await, "linux": who(&linux).await });
    mac.stop().await;
    linux.stop().await;
    copy(mac.home.root(), &to.join(MACHINES[0]));
    copy(linux.home.root(), &to.join(MACHINES[1]));
    save_records(&store, &to.join(RECORDS));
    std::fs::write(to.join(EXPECTED), format!("{expected:#}\n")).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_0_6_0_stored_is_read_and_nobody_signs_in_again() {
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored-state/0.6.0");
    let here = Path::new(env!("CARGO_TARGET_TMPDIR")).join("stored-state");
    let _ = std::fs::remove_dir_all(&here);
    std::fs::create_dir_all(&here).unwrap();
    std::fs::copy(recorded.join(ACCOUNTS), here.join(ACCOUNTS)).unwrap();
    let expected: Value =
        serde_json::from_slice(&std::fs::read(recorded.join(EXPECTED)).unwrap()).unwrap();

    let store = load_records(&recorded.join(RECORDS));
    let accounts = accounts_at(&here.join(ACCOUNTS));
    let (port, _core) = start_node_on(store, vars::complete(), accounts, PORT);
    for slug in MACHINES {
        restore(&recorded.join(slug), &here.join(slug));
    }
    let resume = |slug: &'static str| Machine::resume(here.join(slug), slug, port, "main");
    let (mac, linux) = (resume(MACHINES[0]).await, resume(MACHINES[1]).await);

    // Signed in as before, on the account each had: a second one would have another CID.
    let now = json!({ "mac": who(&mac).await, "linux": who(&linux).await });
    assert_eq!(now, expected);
    // Each still reads what the other seals for it, with the keys it had.
    note(
        &mac,
        &linux,
        MACHINES[1],
        0,
        "after the update, from the mac",
    )
    .await;
    note(&linux, &mac, MACHINES[0], 0, "after the update, from linux").await;
}
