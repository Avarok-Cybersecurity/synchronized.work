//! What an agent is told of a hand-off, and which of its two agents is told.

use serde::{Deserialize, Serialize};
use sw_model::handoff::clock::Due;
use sw_model::handoff::{Actor, Step};

use super::by_name::ByName;
use super::text::{Brief, Listens, Report, Said};

/// What is told: something said, or that nothing was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    Step(Step),
    NotArrived,
    NotTaken,
    Lost,
    Remind,
    /// The node did not take what this agent said.
    NotSent,
    /// The other machine was signed out.
    SignedOut,
}

impl ByName for News {
    fn name(&self) -> &'static str {
        match self {
            Self::Step(s) => s.name(),
            Self::NotArrived => "not_arrived",
            Self::NotTaken => "not_taken_in_time",
            Self::Lost => "machine_does_not_answer",
            Self::Remind => "owner_has_not_answered",
            Self::NotSent => "not_sent",
            Self::SignedOut => "machine_signed_out",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        let silent = [
            Self::NotArrived,
            Self::NotTaken,
            Self::Lost,
            Self::Remind,
            Self::NotSent,
            Self::SignedOut,
        ];
        let silent = silent.into_iter().find(|n| n.name() == name);
        silent.or_else(|| Step::parse(name).map(Self::Step))
    }
}

/// One event, with all that is needed to tell it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub hand: String,
    #[serde(with = "super::by_name")]
    pub news: News,
    pub goal: String,
    /// The machine it came from, and whether that is this one.
    pub device: String,
    pub here: bool,
    /// Absent for the machine itself, or the person at it.
    pub agent: Option<String>,
    /// `machine/agent` of the other side.
    pub other: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<Brief>,
    pub said: Said,
}

/// The two agents of a hand-off, as far as one is told something.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Whom {
    pub offerer: bool,
    pub taker: bool,
}

/// Who is told what `by` said. Whoever said it knows; and nobody is woken for what needs nothing
/// of them: that an offer arrived where it is seen at once, or that a report was checked.
pub fn whom(by: Actor, step: Step, said: Option<&Said>) -> Whom {
    let seen_at_once = said.is_some_and(|s| {
        let machine = s.machine.as_ref();
        let listens = Listens::AtOnce;
        machine.is_some_and(|m| matches!(m, Report::Arrived { listens: l, .. } if *l == listens))
    });
    let offerer = match step {
        Step::Offered | Step::Ping | Step::Here | Step::Checked => false,
        Step::Arrived => !seen_at_once,
        _ => by != Actor::Offerer,
    };
    let taker = matches!(
        step,
        Step::Offered | Step::SentBack | Step::Answered | Step::Cancelled
    );
    Whom { offerer, taker }
}

/// What to tell for something due, and the key it is remembered by once told; `None` for what is
/// done and not told.
pub fn told_when(due: Due) -> Option<(News, String)> {
    let news = match due {
        Due::NotArrived => News::NotArrived,
        Due::NotTaken => News::NotTaken,
        Due::Lost { .. } => News::Lost,
        Due::Remind { .. } => News::Remind,
        Due::Ping => return None,
    };
    let key = match due {
        Due::Lost { since } => format!("{}:{since}", news.name()),
        Due::Remind { turn, times } => format!("{}:{turn}:{times}", news.name()),
        _ => news.name().to_owned(),
    };
    Some((news, key))
}
