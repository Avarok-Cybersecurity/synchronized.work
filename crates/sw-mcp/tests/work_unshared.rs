#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What another person's board says of a repository this user does not share with the project:
//! kept within limits, shown once it is shared, and never before.

use std::collections::BTreeSet;

use sw_mcp::work::state::{Source, UNSHARED_BOARDS, WorkState};
use sw_model::work::Work;

const NOW: u64 = 1_795_000_000_000;
const REPO: &str = "github.com/o/r";

fn work(agent: &str) -> Work {
    Work {
        agent: agent.into(),
        repo: REPO.into(),
        branch: Some("main".into()),
        files: vec!["src/lib.rs".into()],
        summary: "s".into(),
    }
}

fn device(cid: u64) -> Source {
    Source {
        cid,
        id_fp: "them".into(),
        device: format!("d{cid}"),
    }
}

/// A board that came while nothing was shared.
fn unshared(s: &mut WorkState, cid: u64, iat: u64, agent: &str) {
    s.board_in("p", device(cid), iat, iat + 100, vec![(work(agent), iat)]);
    s.show_shared("p", |_| false);
}

fn names(s: &WorkState) -> Vec<String> {
    let all = s.others(&device(1), None, None).into_iter();
    all.map(|o| o.agent).collect()
}

#[test]
fn it_is_shown_once_the_repository_is_shared_and_hidden_when_that_is_taken_back() {
    let mut s = WorkState::default();
    unshared(&mut s, 2, NOW, "b");
    s.show_shared("p", |repo| repo == "github.com/o/other");
    assert!(names(&s).is_empty(), "another repository");
    s.show_shared("p", |repo| repo == REPO);
    assert_eq!(names(&s), ["b"]);
    s.show_shared("p", |_| false);
    assert!(names(&s).is_empty(), "taken back");
}

#[test]
fn nothing_of_it_is_said_before_it_is_shared() {
    let mut s = WorkState::default();
    s.announce(work("a"), NOW, NOW + 100);
    unshared(&mut s, 2, NOW, "b");
    let mine = work("a");
    assert!(s.others(&device(1), Some("a"), Some(&mine)).is_empty());
    assert!(
        s.collisions(&device(1), NOW).is_empty(),
        "nobody is woken for it"
    );
    s.show_shared("p", |_| true);
    assert_eq!(
        s.collisions(&device(1), NOW).len(),
        1,
        "control: it collides"
    );
}

#[test]
fn a_device_keeps_one_board_the_newest() {
    let mut s = WorkState::default();
    unshared(&mut s, 2, NOW, "old");
    unshared(&mut s, 2, NOW + 1, "new");
    unshared(&mut s, 2, NOW, "older again");
    s.show_shared("p", |_| true);
    assert_eq!(names(&s), ["new"]);
}

#[test]
fn only_so_many_boards_are_kept_and_the_oldest_go_first() {
    let mut s = WorkState::default();
    let count = UNSHARED_BOARDS as u64 + 5;
    for n in 0..count {
        unshared(&mut s, n + 2, NOW + n, &format!("agent-{n}"));
    }
    s.show_shared("p", |_| true);
    let kept = names(&s);
    assert_eq!(kept.len(), UNSHARED_BOARDS);
    assert!(!kept.contains(&"agent-4".to_owned()) && kept.contains(&"agent-5".to_owned()));
}

#[test]
fn it_goes_with_its_device_and_with_its_time() {
    let mut s = WorkState::default();
    unshared(&mut s, 2, NOW, "left");
    unshared(&mut s, 3, NOW, "stays");
    s.keep_devices("p", &BTreeSet::from([3]));
    s.show_shared("p", |_| true);
    assert_eq!(names(&s), ["stays"]);
    s.show_shared("p", |_| false);
    s.prune(NOW + 101);
    s.show_shared("p", |_| true);
    assert!(names(&s).is_empty());
}
