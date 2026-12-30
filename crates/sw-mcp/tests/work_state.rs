#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Leases, other Devices' boards and collisions, without a node; and the git checkout an
//! announcement is read from.

use std::collections::BTreeSet;
use std::process::Command;

use sw_mcp::work::checkout::{from_root, read};
use sw_mcp::work::state::{COLLISION_SPACING_MS, Source, WorkState};
use sw_model::work::Work;

const NOW: u64 = 1_795_000_000_000;

fn work(agent: &str, branch: &str, files: &[&str]) -> Work {
    Work {
        agent: agent.into(),
        repo: "github.com/o/r".into(),
        branch: Some(branch.into()),
        files: files.iter().map(|f| (*f).to_owned()).collect(),
        summary: "s".into(),
    }
}

fn device(cid: u64, name: &str) -> Source {
    Source {
        cid,
        id_fp: "me".into(),
        device: name.into(),
    }
}

#[test]
fn a_colliding_board_is_reported_once_and_parallel_work_never() {
    let here = device(1, "mac");
    let mut s = WorkState::default();
    s.announce(work("a", "main", &["src/lib.rs"]), NOW, NOW + 100);
    let apart = vec![(work("b", "feat", &["docs"]), NOW)];
    assert!(s.board_in("own", device(2, "linux"), NOW, NOW + 100, apart));
    assert!(
        s.collisions(&here, NOW).is_empty(),
        "control: same repository only"
    );

    let close = vec![(work("b", "feat", &["src"]), NOW)];
    assert!(s.board_in("own", device(2, "linux"), NOW + 1, NOW + 100, close.clone()));
    let told = s.collisions(&here, NOW);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].agent, "a");
    assert_eq!(told[0].with.device, "linux");
    assert_eq!(told[0].with.overlap.as_ref().unwrap().files, ["src/lib.rs"]);
    assert!(s.board_in("own", device(2, "linux"), NOW + 2, NOW + 100, close.clone()));
    assert!(
        s.collisions(&here, NOW).is_empty(),
        "a renewal says nothing new"
    );
    assert!(
        !s.board_in("own", device(2, "linux"), NOW, NOW + 100, vec![]),
        "an older board"
    );

    s.release("a");
    s.announce(work("a", "main", &["src/lib.rs"]), NOW, NOW + 100);
    let later = NOW + COLLISION_SPACING_MS;
    assert_eq!(s.collisions(&here, later - 1), [], "not so soon after");
    let again = s.collisions(&here, later).len();
    assert_eq!(again, 1, "control: a new announcement is told again");
}

#[test]
fn a_device_that_keeps_naming_new_agents_wakes_nobody_more_often() {
    let here = device(1, "mac");
    let mut s = WorkState::default();
    s.announce(work("a", "main", &["src"]), NOW, NOW + 100);
    let mut told = 0;
    for n in 0..20 {
        let flood = vec![(work(&format!("b{n}"), "main", &["src"]), NOW)];
        assert!(s.board_in("own", device(2, "linux"), NOW + n, NOW + 100, flood));
        told += s.collisions(&here, NOW + n).len();
    }
    assert_eq!(told, 1);
    let other = vec![(work("c", "main", &["src"]), NOW)];
    assert!(s.board_in("own", device(3, "pc"), NOW, NOW + 100, other));
    assert_eq!(s.collisions(&here, NOW).len(), 1, "control: another device");
}

#[test]
fn two_agents_on_one_machine_collide_too_and_a_dead_ones_lease_ends() {
    let here = device(1, "mac");
    let mut s = WorkState::default();
    s.announce(work("a", "main", &["x"]), NOW, NOW + 100);
    s.announce(work("b", "main", &["y"]), NOW, NOW + 50);
    let told = s.collisions(&here, NOW);
    assert_eq!(told.len(), 2, "both hear of the shared branch");
    assert_eq!(told[0].with.cid, None);
    s.prune(NOW + 60);
    assert_eq!(s.mine().count(), 1);
    s.announce(work("a", "main", &["x"]), NOW + 60, NOW + 200);
    assert_eq!(
        s.mine().next().unwrap().since,
        NOW,
        "a renewal keeps its start"
    );
}

#[test]
fn boards_go_with_their_device_and_one_agent_on_two_boards_is_shown_once() {
    let here = device(1, "mac");
    let mut s = WorkState::default();
    let items = vec![(work("b", "feat", &["src"]), NOW)];
    s.board_in("own", device(2, "linux"), NOW, NOW + 100, items.clone());
    s.board_in("p", device(2, "linux"), NOW, NOW + 100, items);
    assert_eq!(s.others(&here, None, None).len(), 1);
    s.keep_devices("own", &BTreeSet::from([2]));
    s.keep_devices("p", &BTreeSet::from([3]));
    assert_eq!(s.others(&here, None, None).len(), 1, "still in `own`");
    s.keep_devices("own", &BTreeSet::new());
    assert!(s.others(&here, None, None).is_empty());
}

#[test]
fn the_checkout_is_read_without_the_remotes_credentials() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("checkout-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let git = |args: &[&str]| {
        let ok = Command::new("git").arg("-C").arg(&dir).args(args).output();
        assert!(ok.unwrap().status.success(), "{args:?}");
    };
    git(&["init", "-q", "-b", "feat/x"]);
    let local = read(&dir.join("sub")).unwrap();
    assert_eq!(local.repo, "local/checkout-test", "control: no remote");
    let remote = "https://someone:s3cret@Example.com/O/R.git";
    git(&["remote", "add", "origin", remote]);
    let c = read(&dir.join("sub")).unwrap();
    assert_eq!(
        (c.repo.as_str(), c.branch.as_deref()),
        ("example.com/o/r", Some("feat/x"))
    );
    let inside = c.root.join("src/a.rs");
    assert_eq!(
        from_root(&c.root, inside.to_str().unwrap()).unwrap(),
        "src/a.rs"
    );
    assert_eq!(from_root(&c.root, "src/a.rs").unwrap(), "src/a.rs");
    assert!(from_root(&c.root, "/elsewhere/a.rs").is_err());
}
