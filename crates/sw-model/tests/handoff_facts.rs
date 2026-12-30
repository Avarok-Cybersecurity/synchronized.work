#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Everybody who knows the same facts sees the same hand-off: whatever order they came in, and
//! however often.

#[path = "support/facts.rs"]
mod support;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use support::*;
use sw_model::handoff::{Asked, Fact, State, Step as S, standing};

/// A fixed sequence of numbers, so that a failure can be run again.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % n
    }

    /// `facts` in another order, some of them more than once.
    fn mixed(&mut self, facts: &[Fact]) -> Vec<Fact> {
        let mut out = facts.to_vec();
        for _ in 0..self.below(facts.len() + 1) {
            out.push(facts[self.below(facts.len())].clone());
        }
        for i in (1..out.len()).rev() {
            out.swap(i, self.below(i + 1));
        }
        out
    }
}

/// Everything anybody could say in a hand-off's first turns, also at the same turn, also who may
/// not say it.
fn anything() -> Vec<Fact> {
    let mut all = vec![
        fact("mac/ada", S::Offered, 0, 0),
        fact("dgx", S::Arrived, 0, 1),
    ];
    let who = ["mac/ada", "mac", "dgx/bob", "dgx", "dgx/eve", "nas/ada"];
    for step in S::ALL.iter().filter(|s| **s != S::Offered) {
        for (i, who) in who.iter().enumerate() {
            for turn in 0..5 {
                all.push(fact(who, *step, turn, i as u64 + u64::from(turn)));
            }
        }
    }
    all
}

#[test]
fn the_same_facts_in_any_order_and_repeated_give_the_same_standing() {
    let mut dice = Dice(7);
    let all = anything();
    let mut reached = std::collections::BTreeSet::new();
    for _ in 0..3_000 {
        // The offer, and some facts of some kinds: another set each time.
        let mut some = vec![all[0].clone()];
        let (share, kinds) = (1 + dice.below(8), dice.below(1 << S::ALL.len()));
        let kind = |f: &Fact| S::ALL.iter().position(|s| *s == f.step).unwrap();
        let mut rest: Vec<Fact> = all[1..].to_vec();
        rest.retain(|f| kinds >> kind(f) & 1 == 1 && dice.below(share) == 0);
        some.extend(rest);
        let once = stands(&some);
        for _ in 0..4 {
            assert_eq!(stands(&dice.mixed(&some)), once, "{some:#?}");
        }
        reached.insert(once.state.name());
    }
    assert_eq!(reached.len(), State::ALL.len(), "control: {reached:?}");
}

/// Both sides move at the same turn while out of touch.
#[test]
fn a_cancellation_counts_before_whatever_was_said_at_the_same_turn() {
    let offer = fact("mac/ada", S::Offered, 0, 0);
    let taken = fact("dgx/bob", S::Taken, 1, 1);
    let done = fact("dgx/bob", S::Finished, 2, 9);
    // Later by the clock, and still the one that counts.
    let cancelled = fact("mac/ada", S::Cancelled, 1, 5);
    let there = stands(&[offer.clone(), taken.clone(), done.clone()]);
    assert_eq!((there.state, there.turn), (State::Finished, 2));
    let here = stands(&[offer.clone(), cancelled.clone()]);
    assert_eq!(here.state, State::Cancelled);
    let both = stands(&[offer.clone(), taken.clone(), done, cancelled.clone()]);
    assert_eq!((both.state, both.turn), (State::Cancelled, 1));
    assert_eq!(both.moves, [offer.id, cancelled.id]);
}

#[test]
fn a_person_counts_before_an_agent_and_both_answers_lead_on() {
    let mut facts = vec![
        fact("mac/ada", S::Offered, 0, 0),
        fact("dgx/bob", S::Taken, 1, 1),
        fact("dgx/bob", S::Asks(Asked::Offerer), 2, 2),
        fact("mac/ada", S::Answered, 3, 3),
        fact("dgx/bob", S::Finished, 4, 6),
    ];
    assert_eq!(stands(&facts).state, State::Finished);
    let person = fact("mac", S::Answered, 3, 4);
    facts.push(person.clone());
    let now = stands(&facts);
    assert_eq!(now.state, State::Finished);
    assert_eq!(now.moves[3], person.id);
}

/// A move is not counted before the ones it follows are known.
#[test]
fn a_gap_waits_until_it_is_filled() {
    let offer = fact("mac/ada", S::Offered, 0, 0);
    let taken = fact("dgx/bob", S::Taken, 1, 1);
    let done = fact("dgx/bob", S::Finished, 2, 2);
    assert_eq!(standing([&taken, &done], |_| true), None, "no offer yet");
    let gap = stands(&[done.clone(), offer.clone()]);
    assert_eq!(gap.state, State::Offered);
    assert_eq!(stands(&[done, taken, offer]).state, State::Finished);
}

#[test]
fn a_stranger_and_somebody_else_s_offer_change_nothing() {
    let offer = fact("mac/ada", S::Offered, 0, 0);
    let mut forged = fact("aaa/eve", S::Offered, 0, 0);
    forged.to = Some(party("aaa", "eve"));
    let facts = [
        offer.clone(),
        forged,
        fact("dgx/eve", S::Taken, 1, 1),
        fact("nas/bob", S::Taken, 1, 1),
        fact("nas", S::Cancelled, 1, 1),
        fact("mac", S::Quiet, 0, 1),
    ];
    assert_eq!(stands(&facts), stands(&[offer]));
}
