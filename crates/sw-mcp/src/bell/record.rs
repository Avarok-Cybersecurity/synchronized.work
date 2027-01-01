//! When a bell is rung (pure). An agent is rung for what no waiter took, once for all that
//! waits. If it leaves that unanswered it is rung again, ever later, and then not until there is
//! something new.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::door::Rang;

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

/// How long something waits before a ring. A waiter is away between two events, and for five
/// seconds when the daemon restarts; that is no absence.
pub const GRACE_MS: u64 = 10 * SECOND;
/// The least time between two requests, whatever they are for.
pub const APART_MS: u64 = MINUTE;
/// The most requests in an hour; the makers of such doors allow a few hundred.
pub const PER_HOUR: usize = 30;
/// How long after each ring that nothing came of the next one is.
pub const AGAIN_MS: [u64; 3] = [10 * MINUTE, HOUR, 6 * HOUR];
/// How long after each failed request in a row the next one is; after the last, no more.
pub const RETRY_MS: [u64; 5] = [MINUTE, 5 * MINUTE, 15 * MINUTE, HOUR, 6 * HOUR];
/// The longest that something new waits for such a next request.
pub const RETRY_NEW_MS: u64 = 5 * MINUTE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    pub at_ms: u64,
    /// Absent until the answer is there, and for good if the daemon stopped before it.
    pub rang: Option<Rang>,
}

/// What is remembered of one agent's bell. It is stored, so that a restart neither forgets what
/// waits nor rings twice for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// The events the agent was rung for, was handed or has looked at.
    told: BTreeSet<u64>,
    /// Those of them that are over once seen.
    seen: BTreeSet<u64>,
    told_ms: u64,
    /// How often it was told of what it was last told.
    times: usize,
    /// Failed requests in a row.
    failed: usize,
    /// The requests of the last hour.
    calls: Vec<u64>,
    last: Option<Last>,
    #[serde(skip)]
    untaken: Option<Untaken>,
}

/// Since when something waits that no waiter takes, and whether any of it is new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Untaken {
    new: bool,
    since_ms: u64,
}

impl Record {
    pub fn last(&self) -> Option<Last> {
        self.last
    }

    pub fn has_seen(&self, cursor: u64) -> bool {
        self.seen.contains(&cursor)
    }

    fn any_new(&self, waiting: &BTreeSet<u64>) -> bool {
        !waiting.is_subset(&self.told)
    }

    /// Whether to ring now for `waiting`, after every waiter took what it takes. `listening`:
    /// somebody still waits under the agent's name, and will answer for what it was told.
    pub fn is_due(&mut self, waiting: &BTreeSet<u64>, listening: bool, now_ms: u64) -> bool {
        // A clock that was set back must not hold a ring up for as long.
        self.told_ms = self.told_ms.min(now_ms);
        self.calls.retain(|at| *at <= now_ms && now_ms - at < HOUR);
        if waiting.is_empty() {
            self.failed = 0;
        }
        let new = self.any_new(waiting);
        if waiting.is_empty() || (listening && !new) {
            self.untaken = None;
            return false;
        }
        let since_ms = match self.untaken {
            Some(u) if u.new || !new => u.since_ms,
            _ => now_ms,
        };
        self.untaken = Some(Untaken { new, since_ms });
        let wanted = if let Some(tried) = self.failed.checked_sub(1) {
            let longest = if new { RETRY_NEW_MS } else { u64::MAX };
            let gap = RETRY_MS.get(tried);
            gap.map(|gap| self.told_ms + (*gap).min(longest))
        } else if new {
            Some(0)
        } else {
            let rung = self.times.saturating_sub(1);
            AGAIN_MS.get(rung).map(|gap| self.told_ms + gap)
        };
        wanted.is_some_and(|at| now_ms >= at.max(since_ms + GRACE_MS)) && self.may_call(now_ms)
    }

    /// Whether the limits allow a request now.
    pub fn may_call(&self, now_ms: u64) -> bool {
        self.calls.len() < PER_HOUR && self.calls.iter().all(|at| at + APART_MS <= now_ms)
    }

    /// A request for `waiting` goes out. It counts as told until [`Self::ended`] says otherwise:
    /// a daemon that stops in between does not ring again for the same.
    pub fn begins(&mut self, waiting: &BTreeSet<u64>, now_ms: u64) {
        if self.any_new(waiting) {
            self.times = 1;
        } else if self.failed == 0 {
            self.times = self.times.saturating_add(1);
        }
        self.told.extend(waiting);
        self.told_ms = now_ms;
        self.calls.push(now_ms);
        self.last = Some(Last {
            at_ms: now_ms,
            rang: None,
        });
    }

    /// What came of it. A refusal is not tried again at once, as it would be the same: the next
    /// ring is the one an unanswered ring has.
    pub fn ended(&mut self, rang: Rang) {
        if let Some(last) = &mut self.last {
            last.rang = Some(rang);
        }
        match rang {
            Rang::Started | Rang::Refused(_) => self.failed = 0,
            Rang::Busy(_) | Rang::TimedOut | Rang::NotReached => self.failed += 1,
        }
        if self.failed > RETRY_MS.len() {
            // Given up, until something new waits.
            self.failed = 0;
            self.times = AGAIN_MS.len() + 1;
        }
    }

    /// The agent was handed `shown`, or looked at it; `over` is what of it is over with that.
    /// Answers whether that is news.
    pub fn was_shown(
        &mut self,
        shown: &BTreeSet<u64>,
        over: impl IntoIterator<Item = u64>,
        now_ms: u64,
    ) -> bool {
        if shown.is_empty() {
            return false;
        }
        let had = self.seen.len();
        self.seen.extend(over);
        let news = self.failed > 0 || self.any_new(shown);
        if news {
            self.told.extend(shown);
            (self.told_ms, self.times, self.failed) = (now_ms, 1, 0);
        }
        news || self.seen.len() > had
    }

    /// Forgets events that are gone: those before `first` or after `newest`.
    pub fn keep(&mut self, first: u64, newest: u64) {
        let there = |c: &u64| (first..=newest).contains(c);
        self.told.retain(there);
        self.seen.retain(there);
    }

    /// The bell is another one: whatever waits is rung for again. The requests still count.
    pub fn anew(&mut self) {
        *self = Self {
            calls: std::mem::take(&mut self.calls),
            seen: std::mem::take(&mut self.seen),
            ..Self::default()
        };
    }
}
