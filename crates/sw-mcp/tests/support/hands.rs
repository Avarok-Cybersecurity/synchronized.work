//! Two machines of one person and the hand-offs between their agents.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sw_mcp::ipc::{Request, call_async};

use super::link::Link;
use super::mcp::Mcp;
use super::pad_world::{MemStore, person, start_node};
use super::world::*;

pub struct Pair {
    pub mac: Machine,
    pub dgx: Machine,
    /// Between `dgx` and the node.
    pub link: Link,
}

/// `mac` and `dgx`, each knowing the other, with hand-offs allowed on the second.
pub async fn pair(test: &str) -> Pair {
    let (port, _core) = start_node(MemStore::default());
    let (who, _) = person(0xB2);
    let link = Link::to(port).await;
    let mac = Machine::start(test, "mac", &who, port, "main").await;
    let dgx = Machine::start(test, "dgx", &who, link.port, "gpu").await;
    for m in [&mac, &dgx] {
        sees(m, 2).await;
    }
    let (code, out) = dgx.cli(&["pad", "trust-own-devices"]).await;
    assert_eq!(code, Some(0), "{out}");
    Pair { mac, dgx, link }
}

/// Waits until `m` lists `n` devices of its person.
pub async fn sees(m: &Machine, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let (_, v) = m.cli(&["device", "list"]).await;
        if devices(&v) == n {
            return;
        }
        assert!(Instant::now() < deadline, "{v}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// A session of the agent `name` on `m`, over MCP.
pub async fn session(m: &Machine, name: &str) -> Mcp {
    let args = ["--as", name];
    let home = m.home.root();
    Mcp::start_as(home, &m.checkout, "wake-test", &args).await.0
}

pub fn job(to: &str) -> Value {
    json!({"to": to, "goal": "count the tests", "done_means": "the number, with the command",
        "answer_by_minutes": 30})
}

/// `job` with more or other fields.
pub fn job_with(to: &str, more: Value) -> Value {
    let mut job = job(to);
    for (k, v) in more.as_object().unwrap() {
        job[k] = v.clone();
    }
    job
}

pub async fn offer(from: &mut Mcp, job: Value) -> String {
    let offer = from.tool("handoff_offer", job).await.unwrap();
    offer["hand"].as_str().unwrap().to_owned()
}

pub fn say(hand: &str, step: &str) -> Value {
    json!({"hand": hand, "step": step, "text": "because", "seen": ["`cargo test`: 412 passed"]})
}

/// What the daemon of `m` tells the agent `name` next, within `secs`; that the machines met is
/// left out.
pub async fn told(m: &Machine, name: &str, after: &mut u64, secs: u64) -> Option<Value> {
    loop {
        let wait = Request::PadWait {
            after: *after,
            max_wait_s: secs,
            agent: None,
        };
        let wait = Request::As {
            name: name.into(),
            request: Box::new(wait),
        };
        let ipc = m.home.ipc().clone();
        let v = call_async(ipc, wait, secs + 5).await.unwrap();
        if !v["timeout"].is_null() {
            return None;
        }
        *after = v["cursor"].as_u64().unwrap();
        if v["kind"] != json!("device_added") {
            return Some(v);
        }
    }
}

/// The same, of which the news must be `news`.
pub async fn told_of(m: &Machine, name: &str, after: &mut u64, secs: u64, news: &str) -> Value {
    let v = told(m, name, after, secs).await;
    let v = v.unwrap_or_else(|| panic!("{name} was not told: {news}"));
    assert_eq!(v["hand_off"]["news"], json!(news), "{v}");
    v
}

/// The hand-off `hand` as `m` has it; nothing while its daemon starts.
pub async fn seen(m: &Machine, hand: &str) -> Value {
    let (_, v) = m.cli(&["hand", "list", "--over"]).await;
    let mut all = v["hand_offs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| h["hand"] == json!(hand));
    all.next().cloned().unwrap_or(Value::Null)
}

/// Waits until `m` has `hand` in `state`.
pub async fn stands(m: &Machine, hand: &str, state: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let v = seen(m, hand).await;
        if v["state"] == json!(state) {
            return v;
        }
        assert!(Instant::now() < deadline, "not {state}: {v}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
