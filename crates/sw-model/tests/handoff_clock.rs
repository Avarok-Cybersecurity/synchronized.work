#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! When a hand-off's silence is somebody's business.

#[path = "support/facts.rs"]
mod support;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use support::*;
use sw_model::handoff::clock::*;
use sw_model::handoff::{Asked, Fact, Step as S};

const LIMITS: Limits = Limits {
    answer_by: T0 + 30 * MIN,
    quiet_ms: 20 * MIN,
    no_answer_ms: 2 * MIN,
    remind_ms: 24 * 60 * MIN,
};

fn at(facts: &[Fact], minute: u64) -> Vec<Due> {
    due(&stands(facts), LIMITS, Some(T0), T0 + minute * MIN)
}

fn offer() -> Fact {
    fact("mac/ada", S::Offered, 0, 0)
}

fn lost(minute: u64) -> Due {
    Due::Lost {
        since: T0 + minute * MIN,
    }
}

#[test]
fn an_offer_that_does_not_arrive_or_is_not_taken_is_due() {
    assert_eq!(at(&[offer()], 1), []);
    assert_eq!(at(&[offer()], 2), [Due::NotArrived]);
    assert_eq!(at(&[offer()], 30), [Due::NotTaken, Due::NotArrived]);
    let arrived = [offer(), fact("dgx", S::Arrived, 0, 1)];
    assert_eq!(at(&arrived, 29), [], "control");
    assert_eq!(at(&arrived, 30), [Due::NotTaken, Due::Ping]);
    let taken = [offer(), fact("dgx/bob", S::Taken, 1, 1)];
    assert_eq!(at(&taken, 29), [], "taken says that it arrived");
}

#[test]
fn at_answer_by_the_machine_is_asked_and_two_minutes_later_it_is_lost() {
    let ping = |minute| fact("mac", S::Ping, 1, minute);
    let mut facts = vec![offer(), fact("dgx/bob", S::Taken, 1, 1)];
    assert_eq!(at(&facts, 29), []);
    assert_eq!(at(&facts, 30), [Due::Ping]);
    facts.push(ping(30));
    assert_eq!(at(&facts, 31), []);
    assert_eq!(at(&facts, 32), [lost(30)]);
    let mut there = facts.clone();
    there.push(here(&facts[2], 31));
    assert_eq!(at(&there, 32), [], "control: it answered");
    assert_eq!(at(&there, 50), [Due::Ping], "and is asked again");
    // Asked at 30, 50 and 70: the next time is as far off as all that was.
    facts.extend([ping(50), ping(70)]);
    assert_eq!(at(&facts, 109), [lost(30)]);
    assert_eq!(at(&facts, 110), [lost(30), Due::Ping]);
    facts.push(fact("dgx/bob", S::Finished, 2, 80));
    assert_eq!(at(&facts, 110), [], "nobody waits for that machine now");
}

#[test]
fn a_machine_that_was_itself_away_blames_nobody() {
    let facts = [
        offer(),
        fact("dgx/bob", S::Taken, 1, 1),
        fact("mac", S::Ping, 1, 30),
    ];
    let now = |connected: Option<u64>| {
        let connected = connected.map(|m| T0 + m * MIN);
        due(&stands(&facts), LIMITS, connected, T0 + 40 * MIN)
    };
    assert_eq!(now(None), []);
    assert_eq!(now(Some(39)), []);
    assert_eq!(now(Some(38)), [lost(30)]);
}

#[test]
fn a_person_is_reminded_once_a_day_and_an_agent_is_not() {
    let day = 24 * 60;
    let asks = |of| {
        [
            offer(),
            fact("dgx/bob", S::Taken, 1, 0),
            fact("dgx/bob", S::Asks(of), 2, 0),
        ]
    };
    let remind = |times| Due::Remind { turn: 2, times };
    let owner = asks(Asked::Owner);
    assert_eq!(at(&owner, day - 1), []);
    assert_eq!(at(&owner, day), [remind(1)]);
    assert_eq!(at(&owner, 2 * day), [remind(2)]);
    assert_eq!(at(&asks(Asked::Offerer), 2 * day), []);
}

#[test]
fn quiet_is_counted_from_the_last_sign_of_life() {
    let working = stands(&[offer(), fact("dgx/bob", S::Taken, 1, 10)]);
    let since = |acted: Option<u64>, now| {
        let acted = acted.map(|m| T0 + m * MIN);
        let since = quiet_since(&working, acted, 5 * MIN, T0 + now * MIN);
        since.map(|at| (at - T0) / MIN)
    };
    assert_eq!((since(None, 14), since(None, 15)), (None, Some(10)));
    assert_eq!(since(Some(3), 15), Some(10), "before it was taken");
    assert_eq!((since(Some(13), 17), since(Some(13), 18)), (None, Some(13)));
    for facts in [
        vec![offer()],
        vec![offer(), fact("dgx/bob", S::Declined, 1, 1)],
    ] {
        assert_eq!(
            quiet_since(&stands(&facts), None, MIN, T0 + 500 * MIN),
            None
        );
    }
}

#[test]
fn a_report_of_quiet_ends_with_the_next_move() {
    let quiet = fact("dgx", S::Quiet, 1, 25);
    let mut facts = vec![offer(), fact("dgx/bob", S::Taken, 1, 1), quiet.clone()];
    assert_eq!(stands(&facts).quiet, Some(quiet.id));
    facts.push(fact("dgx/bob", S::Asks(Asked::Offerer), 2, 26));
    facts.push(fact("mac/ada", S::Answered, 3, 27));
    assert_eq!(stands(&facts).quiet, None, "at work again");
}

#[test]
fn a_full_machine_has_no_room() {
    assert!(has_room(0, 1) && has_room(2, 3));
    assert!(!has_room(1, 1) && !has_room(4, 3));
}
