#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Two machines of one person may have one name.

mod support;

use serde_json::Value;
use support::pad_world::*;
use sw_mcp::ipc::Request;

fn post(body: &str) -> Request {
    Request::PadPost {
        project: None,
        to: None,
        body: body.into(),
        refs: Vec::new(),
    }
}

fn devices(n: usize) -> impl Fn(&Value) -> bool {
    move |v| v["devices"].as_array().is_some_and(|d| d.len() == n)
}

#[tokio::test(flavor = "multi_thread")]
async fn two_machines_with_one_name_both_connect_and_reach_each_other() {
    let (me, _) = person(0xA6);
    let one = home_named("same-1", "laptop", &me).await;
    let two = home_named("same-2", "laptop", &me).await;
    let (port, _core) = start_node(MemStore::default());
    let _one = Running::start(&one, port);
    let _two = Running::start(&two, port);
    until(&one, 120, Request::Devices, devices(2)).await;
    until(&two, 120, Request::Devices, devices(2)).await;
    ask(&one, post("from one"), 60).await.unwrap();
    ask(&two, post("from two"), 60).await.unwrap();
    let has = |text: &'static str| move |v: &Value| v.to_string().contains(text);
    until(
        &one,
        60,
        Request::PadInbox { project: None },
        has("from two"),
    )
    .await;
    until(
        &two,
        60,
        Request::PadInbox { project: None },
        has("from one"),
    )
    .await;
}
