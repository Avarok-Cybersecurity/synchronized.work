#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Work boards at the node: who receives one, how long it stays, and what the node can read.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::space::own_space;
use sw_model::work::Work;
use sw_node::core::NodeCore;
use sw_protocol::pad::{open_work, seal_work};
use sw_protocol::payload::work::board_limits::LIFETIME_MS;
use sw_protocol::payload::*;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::issuer;

const FILE: &str = "src/secret-plan.rs";

fn board(w: &mut Pad, project: &str, who: u8, to: &[u8], life: u64) -> Vec<u8> {
    let work = Work {
        agent: "a1".into(),
        repo: "github.com/o/hidden-repo".into(),
        branch: Some("feat/hidden-branch".into()),
        files: vec![FILE.into()],
        summary: "hidden summary".into(),
    };
    let text = WorkText {
        agents: vec![WorkItem::new(work, NOW)],
    };
    let body = seal_work(
        &text,
        (project, w.dev(who).cid),
        &w.recipients(to),
        &mut LabelledEntropy::new("w"),
    )
    .unwrap();
    let proof = Bytes(w.dev(who).proof.clone());
    let payload = Payload::WorkBoard(WorkBoard {
        project: project.into(),
        body,
        proof,
    });
    w.signed(who, payload, life)
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

#[test]
fn my_other_machine_sees_my_work_now_and_when_it_connects_and_the_latest_wins() {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    w.enrol(5);
    let first = board(&mut w, &own, 1, &[5], LIFETIME_MS);
    let sent = w.raw(101, &first).unwrap();
    assert_eq!(reached(&sent, &first), vec![105]);
    assert_eq!(receipts(&sent), vec![(101, true, None)]);
    let second = board(&mut w, &own, 1, &[5], LIFETIME_MS);
    w.raw(101, &second).unwrap();
    let mut node = NodeCore::new(support::rules(&issuer()));
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    let sent = w.online(105);
    assert_eq!(reached(&sent, &second), vec![105], "kept across a restart");
    assert!(reached(&sent, &first).is_empty(), "replaced");
}

#[test]
fn the_node_stores_no_repository_branch_file_or_summary() {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    w.enrol(5);
    let bytes = board(&mut w, &own, 1, &[5], LIFETIME_MS);
    w.raw(101, &bytes).unwrap();
    let stored = w
        .stored
        .iter()
        .find(|(k, _)| k.starts_with("work/"))
        .unwrap();
    for word in ["hidden", FILE] {
        for (k, v) in &w.stored {
            assert!(!contains(v, word) && !k.contains(word), "{word} in {k}");
        }
    }
    // Control: the reader it is sealed to does find them in those very bytes.
    let sw_protocol::signed::SwMessage::Signed { signed, .. } =
        sw_protocol::signed::SwMessage::from_bytes(stored.1).unwrap()
    else {
        panic!("signed")
    };
    let body = sw_protocol::body::Body::from_bytes(&signed.body.0).unwrap();
    let Payload::WorkBoard(b) = body.payload else {
        panic!("a board")
    };
    let text = open_work(&b.body, (&own, 101), 105, &w.e.kem).unwrap();
    assert_eq!(text.agents[0].files, vec![FILE.to_owned()]);
    assert!(
        open_work(&b.body, (&own, 101), 105, &w.b.kem).is_err(),
        "another Device's key"
    );
}

#[test]
fn a_board_goes_only_to_members_and_only_members_write_one() {
    let mut w = Pad::standard();
    let good = board(&mut w, "p", 1, &[2, 3], LIFETIME_MS);
    assert_eq!(
        reached(&w.raw(101, &good).unwrap(), &good),
        vec![102, 103],
        "control"
    );
    let to_stranger = board(&mut w, "p", 1, &[2, 4], LIFETIME_MS);
    let sent = w.raw(101, &to_stranger).unwrap();
    assert_eq!(
        receipts(&sent),
        vec![(101, false, Some("BadRecipients".into()))]
    );
    let by_stranger = board(&mut w, "p", 4, &[2], LIFETIME_MS);
    let sent = w.raw(104, &by_stranger).unwrap();
    assert_eq!(
        receipts(&sent),
        vec![(104, false, Some("NotAMember".into()))]
    );
}

#[test]
fn closing_the_project_stops_its_boards_reaching_former_co_workers() {
    let mut w = Pad::standard();
    let bytes = board(&mut w, "p", 1, &[2], LIFETIME_MS);
    w.raw(101, &bytes).unwrap();
    assert_eq!(
        reached(&w.online(102), &bytes),
        vec![102],
        "control: a co-worker catches up"
    );
    let close = Payload::TaskWrite(TaskWrite {
        op: TaskOp::Update,
        task_id: "p".into(),
        fields: TaskFields {
            tier: Some(sw_model::tier::TierName::Off),
            ..TaskFields::EMPTY
        },
    });
    w.send(1, close, 60_000).unwrap();
    assert!(reached(&w.online(102), &bytes).is_empty(), "tier off");
}

#[test]
fn a_board_expires_and_a_flood_is_refused() {
    let mut w = Pad::standard();
    let short = board(&mut w, "p", 1, &[2], 1000);
    w.raw(101, &short).unwrap();
    assert!(w.stored.keys().any(|k| k.starts_with("work/")), "control");
    let later = w.node.connected(102, NOW + 1000);
    assert!(reached(&w.apply(later), &short).is_empty());
    assert!(
        !w.stored.keys().any(|k| k.starts_with("work/")),
        "deleted from storage"
    );
    let limit = support::rules(&issuer()).limits.work_rate_per_min;
    for _ in 1..limit {
        let b = board(&mut w, "p", 1, &[2], LIFETIME_MS);
        assert!(receipts(&w.raw(101, &b).unwrap())[0].1);
    }
    let over = board(&mut w, "p", 1, &[2], LIFETIME_MS);
    let sent = w.raw(101, &over).unwrap();
    assert_eq!(
        receipts(&sent),
        vec![(101, false, Some("RateLimited".into()))]
    );
}
