//! From what was said to where a hand-off stands. A move names its turn: the first after the
//! offer is 1, and each is made by somebody who knew the ones before. Two machines out of touch
//! can both make the same turn; then one fixed rule says which counts, so that they agree again
//! as soon as they know the same.

use std::collections::{BTreeMap, BTreeSet};

use super::{Actor, State, Step, after};

/// An agent on a machine, whose key only that machine has.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Party {
    pub machine: String,
    pub agent: String,
}

/// One thing said, signed by its machine. Facts are only ever added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    /// Names the whole of what was said, so two different facts never share one.
    pub id: String,
    pub machine: String,
    /// Absent for the machine itself, or the person at it.
    pub agent: Option<String>,
    pub step: Step,
    /// The turn a move is; for a report, the turn it was made in.
    pub turn: u32,
    /// When, by its machine's clock. Decides nothing between two machines.
    pub at: u64,
    /// Whom an offer is for.
    pub to: Option<Party>,
    /// The ping a `Here` answers.
    pub answers: Option<String>,
}

/// Where a hand-off stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub offered_by: Party,
    pub offered_to: Party,
    pub state: State,
    pub turn: u32,
    /// When it came to stand there.
    pub since: u64,
    /// The offer and the moves that count, in turn.
    pub moves: Vec<String>,
    /// What the machine it was offered to said on its arrival.
    pub arrived: Option<String>,
    /// The latest report that whoever took it is quiet, if nothing has moved since.
    pub quiet: Option<String>,
    /// When that machine was last asked whether it is there, and the question, if it is open.
    pub pinged: Option<u64>,
    pub ping: Option<String>,
    /// When it was first and last asked, of the questions since its last answer.
    pub unanswered: Option<(u64, u64)>,
}

impl Standing {
    pub fn is_on_one_machine(&self) -> bool {
        self.offered_by.machine == self.offered_to.machine
    }

    /// Whom `agent` on `machine` is to this hand-off, saying `step`; `None` for a stranger.
    pub fn actor(&self, machine: &str, agent: Option<&str>, step: Step) -> Option<Actor> {
        let is = |p: &Party| p.machine == machine;
        let Some(agent) = agent else {
            let asks = is(&self.offered_by);
            return match step {
                Step::Answered | Step::Cancelled => {
                    (asks || is(&self.offered_to)).then_some(Actor::Person)
                }
                Step::Ping => asks.then_some(Actor::OffererMachine),
                _ => is(&self.offered_to).then_some(Actor::TakerMachine),
            };
        };
        let named = |p: &Party| is(p) && p.agent == agent;
        if named(&self.offered_by) {
            Some(Actor::Offerer)
        } else {
            named(&self.offered_to).then_some(Actor::Taker)
        }
    }
}

/// Of several moves made at one turn, the least counts: a cancellation before anything else, then
/// a person's before an agent's, then by the step's place in [`Step`], then by id.
fn precedence(by: Actor, f: &Fact) -> (bool, bool, Step, &str) {
    (
        f.step != Step::Cancelled,
        by != Actor::Person,
        f.step,
        &f.id,
    )
}

/// Where a hand-off stands by `facts`; `None` while its offer is not among them. `opens` says
/// whether a machine may have opened a hand-off of its name.
pub fn standing<'a>(
    facts: impl IntoIterator<Item = &'a Fact>,
    opens: impl Fn(&str) -> bool,
) -> Option<Standing> {
    let facts: BTreeMap<&str, &Fact> = facts.into_iter().map(|f| (f.id.as_str(), f)).collect();
    let offers = facts.values().filter(|f| f.step == Step::Offered);
    let (offer, by, to) = offers
        .filter(|f| opens(&f.machine))
        .find_map(|f| Some((*f, f.agent.clone()?, f.to.clone()?)))?;
    let mut now = Standing {
        offered_by: Party {
            machine: offer.machine.clone(),
            agent: by,
        },
        offered_to: to,
        state: State::Offered,
        turn: 0,
        since: offer.at,
        moves: vec![offer.id.clone()],
        arrived: None,
        quiet: None,
        pinged: None,
        ping: None,
        unanswered: None,
    };
    let mut turns: BTreeMap<u32, Vec<&Fact>> = BTreeMap::new();
    for f in facts.values().filter(|f| f.step.is_move()) {
        turns.entry(f.turn).or_default().push(f);
    }
    while let Some(next) = turns.get(&(now.turn + 1)) {
        let allowed = next.iter().filter_map(|f| {
            let by = now.actor(&f.machine, f.agent.as_deref(), f.step)?;
            let to = after(now.state, by, f.step).ok()?;
            Some((precedence(by, f), to, *f))
        });
        let Some((_, to, f)) = allowed.min_by(|a, b| a.0.cmp(&b.0)) else {
            break;
        };
        now.moves.push(f.id.clone());
        (now.state, now.turn, now.since) = (to, f.turn, f.at);
    }
    reports(&mut now, &facts);
    Some(now)
}

/// What the machines reported of themselves.
fn reports(now: &mut Standing, facts: &BTreeMap<&str, &Fact>) {
    let said = |step: Step| {
        let by = |f: &&Fact| {
            let by = now.actor(&f.machine, f.agent.as_deref(), step);
            by.is_some_and(|by| after(State::Working, by, step).is_ok())
        };
        let mut all: Vec<&Fact> = facts.values().copied().filter(|f| f.step == step).collect();
        all.retain(|f| by(f));
        all.sort_by_key(|f| (f.at, &f.id));
        all
    };
    let arrived = said(Step::Arrived).first().map(|f| f.id.clone());
    let quiet = said(Step::Quiet);
    let quiet = quiet.iter().rfind(|f| f.turn == now.turn);
    let quiet = quiet.filter(|_| now.state == State::Working);
    let quiet = quiet.map(|f| f.id.clone());
    let answered: BTreeSet<String> = said(Step::Here)
        .iter()
        .filter_map(|f| f.answers.clone())
        .collect();
    let pings = said(Step::Ping);
    let open = pings.iter().rev().take_while(|p| !answered.contains(&p.id));
    let open: Vec<&&Fact> = open.collect();
    let (first, last) = (open.last().map(|p| p.at), open.first().map(|p| p.at));
    let ping = open.first().map(|p| p.id.clone());
    let pinged = pings.last().map(|p| p.at);
    (now.pinged, now.ping, now.unanswered) = (pinged, ping, first.zip(last));
    (now.arrived, now.quiet) = (arrived, quiet);
}
