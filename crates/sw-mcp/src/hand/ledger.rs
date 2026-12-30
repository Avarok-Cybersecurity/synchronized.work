//! The hand-offs this Device takes part in, each a set of facts that only grows. Every fact came
//! in a note its machine signed, or was said here. Where one stands is worked out from its facts
//! each time (`sw_model::handoff::standing`) and kept nowhere. Only the daemon reads and writes
//! `hands.json`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use data_encoding::HEXLOWER;
use serde::{Deserialize, Serialize};
use sw_model::handoff::{Fact, Party, Standing, Step, standing};

use super::text::{Brief, Content, Report, Said};

/// More facts than any hand-off comes to; a machine that says more is not listened to.
const FACTS_MAX: usize = 1_000;
/// How much of its machine's key a hand-off's name begins with, so that no other can open it.
const KEY_DIGITS: usize = 16;

/// One fact, as its machine said it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// The id of the key that signed it.
    pub machine: String,
    /// Absent for the machine itself, or the person at it.
    pub agent: Option<String>,
    #[serde(with = "super::by_name")]
    pub step: Step,
    pub turn: u32,
    pub at: u64,
    pub content: Content,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hand {
    /// By [`Event::id`].
    pub facts: BTreeMap<String, Event>,
    /// What the agents here were already told.
    pub told: BTreeSet<String>,
}

/// A fact on its way to a machine, or to the person's app alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parcel {
    pub hand: String,
    pub fact: String,
    pub to: Option<String>,
    pub not_before: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ledger {
    pub hands: BTreeMap<String, Hand>,
    /// When each agent here last did something itself. What a program renews for it is not that.
    pub acted: BTreeMap<String, u64>,
    pub due: VecDeque<Parcel>,
    /// Given to the node, by note id, until it says that it has them.
    pub given: BTreeMap<String, Parcel>,
    /// The notes the node took, until they end.
    pub taken: BTreeMap<String, u64>,
}

/// A new hand-off's name.
pub fn name_for(machine: &str, random: [u8; 4]) -> String {
    let key = machine.get(..KEY_DIGITS).unwrap_or(machine);
    format!("{key}{}", HEXLOWER.encode(&random))
}

impl Event {
    /// Names everything the fact says, so that two that differ never pass for one.
    pub fn id(&self, hand: &str) -> Result<String, String> {
        let bytes = serde_json::to_vec(&(hand, self)).map_err(|e| e.to_string())?;
        Ok(HEXLOWER.encode(&sw_crypto::sha3_256(&bytes)))
    }

    pub fn brief(&self) -> Option<&Brief> {
        match &self.content {
            Content::Brief(b) => Some(b),
            Content::Said(_) => None,
        }
    }

    pub fn said(&self) -> Option<&Said> {
        match &self.content {
            Content::Said(s) => Some(s),
            Content::Brief(_) => None,
        }
    }

    fn fact(&self, id: &str) -> Fact {
        let answers = self.said().and_then(|s| s.machine.as_ref());
        let answers = answers.and_then(|m| match m {
            Report::Here { ping } => Some(ping.clone()),
            _ => None,
        });
        let to = self.brief().map(|b| Party {
            machine: b.for_machine.clone(),
            agent: b.for_agent.clone(),
        });
        Fact {
            id: id.to_owned(),
            machine: self.machine.clone(),
            agent: self.agent.clone(),
            step: self.step,
            turn: self.turn,
            at: self.at,
            to,
            answers,
        }
    }
}

impl Hand {
    /// Where the hand-off `name` stands; `None` while its offer has not come.
    pub fn standing(&self, name: &str) -> Option<Standing> {
        let facts: Vec<Fact> = self.facts.iter().map(|(id, e)| e.fact(id)).collect();
        let opens = |machine: &str| machine.get(..KEY_DIGITS) == name.get(..KEY_DIGITS);
        standing(&facts, opens)
    }

    pub fn brief(&self, now: &Standing) -> Option<&Brief> {
        self.facts.get(now.moves.first()?)?.brief()
    }

    fn last(&self) -> u64 {
        self.facts.values().map(|e| e.at).max().unwrap_or_default()
    }
}

impl Ledger {
    /// Adds a fact; its id, or `None` if it was there.
    pub fn add(&mut self, hand: &str, event: Event) -> Result<Option<String>, String> {
        let id = event.id(hand)?;
        let facts = &mut self.hands.entry(hand.to_owned()).or_default().facts;
        if facts.contains_key(&id) {
            return Ok(None);
        }
        if facts.len() >= FACTS_MAX {
            return Err("too much was said about this hand-off".into());
        }
        facts.insert(id.clone(), event);
        Ok(Some(id))
    }

    pub fn standing(&self, hand: &str) -> Option<Standing> {
        self.hands.get(hand)?.standing(hand)
    }

    /// Every hand-off whose offer is here.
    pub fn all(&self) -> impl Iterator<Item = (&String, &Hand, Standing)> {
        let all = self.hands.iter();
        all.filter_map(|(name, h)| Some((name, h, h.standing(name)?)))
    }

    /// How many of `machine`'s places are taken.
    pub fn held_by(&self, machine: &str) -> usize {
        let held = |s: &Standing| s.offered_to.machine == machine && s.state.is_held();
        self.all().filter(|(_, _, s)| held(s)).count()
    }

    /// Forgets what is over or was never taken once its time is up; work in progress stays.
    pub fn prune(&mut self, now: u64, keep_ms: u64) -> bool {
        let count = |l: &Self| (l.hands.len(), l.acted.len(), l.taken.len());
        let before = count(self);
        self.hands.retain(|name, h| {
            h.last().saturating_add(keep_ms) > now
                || h.standing(name)
                    .is_some_and(|s| s.state.is_open() && s.turn > 0)
        });
        self.acted.retain(|_, at| at.saturating_add(keep_ms) > now);
        self.taken.retain(|_, exp| *exp > now);
        count(self) != before
    }
}
