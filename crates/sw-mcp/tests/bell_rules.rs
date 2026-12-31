#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! When an agent that does not listen is rung, with the time given.

use std::collections::BTreeSet;

use sw_mcp::bell::door::Rang;
use sw_mcp::bell::record::*;

const T: u64 = 1_800_000_000_000;
const NONE: [u64; 0] = [];

fn set(cursors: &[u64]) -> BTreeSet<u64> {
    cursors.iter().copied().collect()
}

/// A bell looked at every second, whose rings all end with `answer`.
struct Bell {
    record: Record,
    now: u64,
    answer: Rang,
}

impl Bell {
    fn new(answer: Rang) -> Self {
        Self {
            record: Record::default(),
            now: T,
            answer,
        }
    }

    /// The seconds after `T` at which it rang in the next `secs`, with `waits` waiting.
    fn rings(&mut self, waits: &[u64], listening: bool, secs: u64) -> Vec<u64> {
        let waits = set(waits);
        let mut rang = Vec::new();
        for _ in 0..secs {
            if self.record.is_due(&waits, listening, self.now) {
                self.record.begins(&waits, self.now);
                self.record.ended(self.answer);
                rang.push((self.now - T) / 1000);
            }
            self.now += 1000;
        }
        rang
    }

    /// The minutes, for what takes hours.
    fn ring_minutes(&mut self, waits: &[u64], hours: u64) -> Vec<u64> {
        let rang = self.rings(waits, false, hours * 3600);
        rang.into_iter().map(|s| s / 60).collect()
    }

    fn restarted(&mut self) {
        let kept = serde_json::to_vec(&self.record).unwrap();
        self.record = serde_json::from_slice(&kept).unwrap();
    }
}

#[test]
fn it_rings_once_after_the_grace_for_all_that_waits() {
    let mut b = Bell::new(Rang::Started);
    assert_eq!(b.rings(&[], false, 100), NONE);
    assert_eq!(b.rings(&[1], false, 5), NONE);
    assert_eq!(b.rings(&[1, 2, 3], false, 500), [100 + GRACE_MS / 1000]);
}

#[test]
fn what_a_waiter_takes_within_the_grace_does_not_ring() {
    let mut b = Bell::new(Rang::Started);
    assert_eq!(b.rings(&[1], false, 9), NONE, "it is re-arming");
    assert!(b.record.was_shown(&set(&[1]), None, b.now));
    assert_eq!(b.rings(&[1], true, 3 * 3600), NONE, "and waits again");
    // It went away without an answer: the first ring has the gap an unanswered ring has.
    assert_eq!(b.rings(&[1], false, 60), [3 * 3600 + 9 + 10]);
}

#[test]
fn somebody_who_waits_but_is_not_handed_it_is_no_listener() {
    let mut b = Bell::new(Rang::Started);
    assert_eq!(b.rings(&[1], true, 60), [10]);
}

#[test]
fn it_rings_at_most_once_a_minute_and_thirty_times_an_hour() {
    let mut b = Bell::new(Rang::Started);
    assert_eq!(b.rings(&[1], false, 11), [10]);
    assert_eq!(
        b.rings(&[1, 2], false, 60),
        [70],
        "a minute after the first"
    );
    let mut waits = vec![1, 2];
    let mut rang = Vec::new();
    for new in 3..3603 {
        waits.push(new);
        rang.extend(b.rings(&waits, false, 1));
    }
    assert!(rang.windows(2).all(|w| w[1] - w[0] >= 60), "{rang:?}");
    let first_hour = rang.iter().filter(|s| **s < 3610).count();
    assert_eq!(first_hour, PER_HOUR - 2, "{rang:?}");
}

#[test]
fn it_rings_again_ever_later_and_then_not_until_there_is_something_new() {
    let mut b = Bell::new(Rang::Started);
    assert_eq!(b.ring_minutes(&[1], 48), [0, 10, 70, 430]);
    let at = 48 * 60;
    assert_eq!(b.ring_minutes(&[1, 2], 3), [at, at + 10, at + 70]);
    assert_eq!(b.ring_minutes(&[], 24), NONE, "all acknowledged");
}

#[test]
fn a_failed_request_is_tried_again_ever_later_and_not_for_ever() {
    let mut b = Bell::new(Rang::NotReached);
    let tries = b.ring_minutes(&[1], 72);
    assert_eq!(tries, [0, 1, 6, 21, 81, 441]);
    assert_eq!(tries.len(), 1 + RETRY_MS.len());
    b.answer = Rang::Started;
    let at = 72 * 60;
    assert_eq!(b.ring_minutes(&[1, 2], 1), [at, at + 10]);
}

#[test]
fn something_new_does_not_wait_out_a_long_failure() {
    let mut b = Bell::new(Rang::Busy(503));
    assert_eq!(b.ring_minutes(&[1], 2), [0, 1, 6, 21, 81]);
    b.answer = Rang::Started;
    assert_eq!(b.ring_minutes(&[1, 2], 1)[0], 120);
}

#[test]
fn a_refusal_is_kept_and_not_repeated_like_a_failure() {
    let mut b = Bell::new(Rang::Refused(401));
    assert_eq!(b.ring_minutes(&[1], 1), [0, 10]);
    assert_eq!(b.record.last().unwrap().rang, Some(Rang::Refused(401)));
    b.answer = Rang::Started;
    b.record.anew();
    assert_eq!(b.rings(&[1], false, 30), [3610], "another key");
}

#[test]
fn a_restart_neither_forgets_nor_rings_twice() {
    let mut b = Bell::new(Rang::Started);
    b.rings(&[1], false, 5);
    b.restarted();
    assert_eq!(b.rings(&[1], false, 20), [15], "not forgotten");
    b.restarted();
    assert_eq!(b.rings(&[1], false, 500), NONE, "not twice");
    // The daemon stopped while the request was on its way.
    b.record.begins(&set(&[1, 2]), b.now);
    b.restarted();
    assert_eq!(b.record.last().unwrap().rang, None);
    assert_eq!(b.rings(&[1, 2], false, 500), NONE);
    assert_eq!(b.rings(&[1, 2], false, 200).len(), 1, "ten minutes later");
}

#[test]
fn what_it_looked_at_is_told_and_does_not_start_the_gaps_again() {
    let mut b = Bell::new(Rang::Started);
    assert!(b.record.was_shown(&set(&[1, 2]), [2], b.now));
    assert!(b.record.has_seen(2) && !b.record.has_seen(1));
    assert!(!b.record.was_shown(&set(&[1, 2]), [2], b.now), "no news");
    assert_eq!(b.rings(&[1], false, 599), NONE);
    let mut b = Bell::new(Rang::Started);
    let mut rang = Vec::new();
    for _ in 0..(24 * 60) {
        let now = b.rings(&[1], false, 60);
        if !now.is_empty() {
            b.record.was_shown(&set(&[1]), None, b.now);
        }
        rang.extend(now);
    }
    assert_eq!(rang.len(), 4, "it reads and never answers: {rang:?}");
}

#[test]
fn events_that_are_gone_are_forgotten() {
    let mut b = Bell::new(Rang::Started);
    b.rings(&[7, 8], false, 20);
    b.record.keep(1, 3);
    assert_eq!(
        b.rings(&[7], false, 100).len(),
        1,
        "the numbers began again"
    );
}

#[test]
fn only_200_is_a_start() {
    for (status, rang) in [
        (200, Rang::Started),
        (202, Rang::Busy(202)),
        (302, Rang::Refused(302)),
        (401, Rang::Refused(401)),
        (404, Rang::Refused(404)),
        (408, Rang::Busy(408)),
        (429, Rang::Busy(429)),
        (500, Rang::Busy(500)),
    ] {
        assert_eq!(Rang::of_status(status), rang);
    }
}
