//! Facts of one hand-off, from `mac/ada` to `dgx/bob`.
#![allow(dead_code, clippy::unwrap_used)]

use sw_model::handoff::{Fact, Party, Standing, Step, standing};

pub const T0: u64 = 1_795_000_000_000;
pub const MIN: u64 = 60_000;

pub fn party(machine: &str, agent: &str) -> Party {
    Party {
        machine: machine.into(),
        agent: agent.into(),
    }
}

/// Said by `who` (`machine/agent`, or a machine alone) at minute `at`.
pub fn fact(who: &str, step: Step, turn: u32, at: u64) -> Fact {
    let (machine, agent) = match who.split_once('/') {
        Some((m, a)) => (m, Some(a.to_owned())),
        None => (who, None),
    };
    Fact {
        id: format!("{who}:{}:{turn}:{at}", step.name()),
        machine: machine.into(),
        agent,
        step,
        turn,
        at: T0 + at * MIN,
        to: (step == Step::Offered).then(|| party("dgx", "bob")),
        answers: None,
    }
}

pub fn here(ping: &Fact, at: u64) -> Fact {
    Fact {
        answers: Some(ping.id.clone()),
        ..fact("dgx", Step::Here, 0, at)
    }
}

pub fn stands(facts: &[Fact]) -> Standing {
    standing(facts, |m| m == "mac").unwrap()
}
