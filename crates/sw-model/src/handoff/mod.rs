//! A hand-off: one piece of work one agent gives another, on the same machine or a different
//! one, until it is checked. Pure. Everybody who takes part keeps the same set of [`Fact`]s, each
//! said by one of them; where the hand-off stands is [`standing`] of that set, whatever order it
//! came in and however often. Which move is allowed, and whose it is, is [`after`]; when silence
//! is somebody's business is [`clock`]. Carrying the facts is `sw-mcp`'s.

pub mod clock;
mod facts;

pub use facts::{Fact, Party, Standing, standing};

/// Size limits of a hand-off (SSOT for every party).
pub mod handoff_limits {
    pub const GOAL_BYTES: usize = 280;
    pub const FILES: usize = crate::work::work_limits::FILES;
}

/// Whose answer a question waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Asked {
    /// The agent that offered the work.
    Offerer,
    /// What only a person may decide: never answered by an agent.
    Owner,
}

/// Where a hand-off stands. An open one that has gone silent keeps its state: whoever took it may
/// still be at work, so [`clock`] only makes a doubt of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Offered,
    /// Taken, and being worked on.
    Working,
    Asked(Asked),
    /// Whoever took it says that it is done; nobody has checked it yet.
    Finished,
    Checked,
    Declined,
    Cancelled,
}

/// Who says something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Actor {
    /// The agent that offered it.
    Offerer,
    /// The program on that agent's machine, by itself.
    OffererMachine,
    /// The agent it was offered to.
    Taker,
    /// The program on that agent's machine, by itself.
    TakerMachine,
    /// The person at either machine.
    Person,
}

/// What is said about a hand-off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    Offered,
    /// It reached the machine it was offered to, which says who listens there.
    Arrived,
    Taken,
    Declined,
    Asks(Asked),
    Answered,
    Finished,
    Checked,
    SentBack,
    Cancelled,
    /// Whoever took it has done nothing for longer than the brief allows.
    Quiet,
    /// Is that machine there?
    Ping,
    /// It is.
    Here,
}

macro_rules! names {
    ($of:ident { $($value:expr => $name:literal),+ $(,)? }) => {
        impl $of {
            pub const ALL: &[Self] = &[$($value),+];

            pub fn name(self) -> &'static str {
                $(if self == $value { return $name; })+
                ""
            }

            pub fn parse(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name() == name)
            }
        }
    };
}

names!(State {
    Self::Offered => "offered",
    Self::Working => "working",
    Self::Asked(Asked::Offerer) => "needs_an_answer",
    Self::Asked(Asked::Owner) => "needs_the_owner",
    Self::Finished => "finished",
    Self::Checked => "checked",
    Self::Declined => "declined",
    Self::Cancelled => "cancelled",
});

names!(Step {
    Self::Offered => "offered",
    Self::Arrived => "arrived",
    Self::Taken => "taken",
    Self::Declined => "declined",
    Self::Asks(Asked::Offerer) => "asks",
    Self::Asks(Asked::Owner) => "asks_owner",
    Self::Answered => "answered",
    Self::Finished => "finished",
    Self::Checked => "checked",
    Self::SentBack => "sent_back",
    Self::Cancelled => "cancelled",
    Self::Quiet => "quiet",
    Self::Ping => "ping",
    Self::Here => "here",
});

impl State {
    /// Whether anything can still come of it.
    pub fn is_open(self) -> bool {
        !matches!(self, Self::Checked | Self::Declined | Self::Cancelled)
    }

    /// Whether it takes one of its taker's machine's places, and its files are held.
    pub fn is_held(self) -> bool {
        matches!(self, Self::Working | Self::Asked(_))
    }
}

impl Step {
    /// Whether it changes where a hand-off stands. The others only report.
    pub fn is_move(self) -> bool {
        !matches!(
            self,
            Self::Offered | Self::Arrived | Self::Quiet | Self::Ping | Self::Here
        )
    }
}

/// Why a move was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAllowed {
    /// That is somebody else's to say.
    NotYours,
    /// Not where the hand-off stands now.
    NotNow,
}

/// Where a hand-off stands after `by` said `step`: the whole table of allowed moves.
pub fn after(state: State, by: Actor, step: Step) -> Result<State, NotAllowed> {
    use Actor as A;
    use State as S;
    let moves = |yours: bool, now: bool, to: State| match (yours, now) {
        (false, _) => Err(NotAllowed::NotYours),
        (true, false) => Err(NotAllowed::NotNow),
        (true, true) => Ok(to),
    };
    let offerer = by == A::Offerer;
    let taker = by == A::Taker;
    match step {
        // An offer makes a hand-off; it moves none.
        Step::Offered => Err(NotAllowed::NotNow),
        Step::Arrived | Step::Here => moves(by == A::TakerMachine, true, state),
        Step::Ping => moves(by == A::OffererMachine, true, state),
        Step::Quiet => moves(by == A::TakerMachine, state == S::Working, state),
        Step::Taken => moves(taker, state == S::Offered, S::Working),
        Step::Declined => {
            let yours = taker || by == A::TakerMachine;
            moves(yours, state == S::Offered, S::Declined)
        }
        Step::Asks(of) => moves(taker, state == S::Working, S::Asked(of)),
        Step::Answered => {
            let yours = by == A::Person || (offerer && state != S::Asked(Asked::Owner));
            moves(yours, matches!(state, S::Asked(_)), S::Working)
        }
        Step::Finished => moves(taker, state == S::Working, S::Finished),
        Step::Checked => moves(offerer, state == S::Finished, S::Checked),
        Step::SentBack => moves(offerer, state == S::Finished, S::Working),
        Step::Cancelled => moves(offerer || by == A::Person, state.is_open(), S::Cancelled),
    }
}
