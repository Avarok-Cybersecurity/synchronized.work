#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! One person, two machines, through the shipped binary over MCP and the production node on
//! the real Citadel SDK (`support::own_flow`).

mod support;

use support::pad_world::{MemStore, start_node};

#[tokio::test(flavor = "multi_thread")]
async fn my_two_machines_see_warn_and_wake_each_other_until_one_is_signed_out() {
    let store = MemStore::default();
    let (port, _core) = start_node(store.clone());
    let stored = || store.0.lock().unwrap().clone().into_iter().collect();
    support::own_flow::run("own", port, stored).await;
}
