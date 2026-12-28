//! Who is in a project, from what its owner's Devices signed. Each Device signs a statement of
//! what it decided itself, with the newest statement of every other Device it had read. The
//! answer depends only on which statements a reader has read and which Devices were signed out,
//! never on the order they came in. (Only one Device's removals of more people than one statement
//! can name are not all kept; an honest node never passes on such statements.)
//!
//! The rules every client applies for itself, whatever the node says:
//! 1. Only a Device with a valid issuer statement for the project's owner decides, by signing (27).
//!    Who the owner is comes from the invite, from the user, or from this Person's own other
//!    Devices (28), and nothing replaces an owner already known.
//! 2. A person is in if a Device that was not signed out lets them in, and names every removal
//!    of them known to the reader as read. A removal it did not name stands, even one by a
//!    Device signed out since, and even if that Device signed something newer without it. So a
//!    missed, late or repeated message can keep somebody out, never bring them back.
//! 3. A project's text is sealed to this Person, the owner, and those who are in; nobody else
//!    the node lists. Notes from anyone else are refused once a statement is held, and marked
//!    as unconfirmed until then.
//! 4. A signed-out Device (26, signed by the same Person) is out at once and for good. Whom it
//!    alone let in is out, and so is an owner it alone had named; its removals stand until
//!    another Device of the owner's lets that person in again. What it had itself ordered (26)
//!    is given again by the Device that signs it out only if the user vouches for it.
//! 5. The owner lets in the person shown with the join request, never one named later.
//!
//! What is left to a dishonest node is to withhold: a Device cannot know what it was not sent.
//! A thief of an owner's Device decides like the owner until that Device is signed out, and can
//! with the node's help still take people out afterwards, not let them in.

use std::collections::{BTreeMap, BTreeSet};

/// What one Device decided about one person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stand<K> {
    /// It lets them in, having read these removals: which Device's, and its `out_at`.
    pub read: Option<BTreeMap<K, u64>>,
    /// The statement in which it last took them out; 0 if it never did. Kept when it lets them
    /// in again: if this Device is signed out, its removal has to outlive its admission.
    pub out_at: u64,
}

impl<K> Default for Stand<K> {
    fn default() -> Self {
        Self {
            read: None,
            out_at: 0,
        }
    }
}

/// One Device's newest statement about one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement<K, P> {
    /// Rises with each statement of this Device.
    pub seq: u64,
    pub people: BTreeMap<P, Stand<K>>,
}

impl<K: Ord, P: Ord> Statement<K, P> {
    /// The same, with other names for Devices and people.
    pub fn renamed<L: Ord, Q: Ord>(
        &self,
        device: impl Fn(&K) -> L,
        person: impl Fn(&P) -> Q,
    ) -> Statement<L, Q> {
        let read = |r: &BTreeMap<K, u64>| r.iter().map(|(k, at)| (device(k), *at)).collect();
        let stand = |s: &Stand<K>| Stand {
            read: s.read.as_ref().map(read),
            out_at: s.out_at,
        };
        let people = self.people.iter();
        Statement {
            seq: self.seq,
            people: people.map(|(p, s)| (person(p), stand(s))).collect(),
        }
    }
}

/// The newest statement of each of the owner's Devices, those signed out included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decisions<K, P> {
    pub by: BTreeMap<K, Statement<K, P>>,
}

impl<K, P> Default for Decisions<K, P> {
    fn default() -> Self {
        Self {
            by: BTreeMap::new(),
        }
    }
}

/// The removals both had read, each as far as both had.
fn common<K: Ord>(read: BTreeMap<K, u64>, other: &BTreeMap<K, u64>) -> BTreeMap<K, u64> {
    let both = read.into_iter();
    both.filter_map(|(k, at)| other.get(&k).map(|o| (k, at.min(*o))))
        .collect()
}

/// Whether a Device was signed out.
pub type Gone<'a, K> = &'a dyn Fn(&K) -> bool;

impl<K: Ord + Clone, P: Ord + Clone> Decisions<K, P> {
    /// When each Device but `me` last took `person` out.
    fn removals<'a>(&'a self, me: &'a K, person: &'a P) -> impl Iterator<Item = (&'a K, u64)> {
        let others = self.by.iter().filter(move |(by, _)| *by != me);
        let out_at = |s: &Statement<K, P>| s.people.get(person).map_or(0, |s| s.out_at);
        others
            .map(move |(by, s)| (by, out_at(s)))
            .filter(|(_, at)| *at > 0)
    }

    /// `by` lets `person` in, and had read every removal of them known here.
    pub fn lets_in(&self, by: &K, person: &P) -> bool {
        let own = self.by.get(by).and_then(|s| s.people.get(person));
        own.and_then(|s| s.read.as_ref()).is_some_and(|read| {
            let mut all = self.removals(by, person);
            all.all(|(other, at)| read.get(other).is_some_and(|r| *r >= at))
        })
    }

    pub fn is_in(&self, person: &P, gone: Gone<'_, K>) -> bool {
        self.by
            .keys()
            .any(|by| !gone(by) && self.lets_in(by, person))
    }

    pub fn members(&self, gone: Gone<'_, K>) -> BTreeSet<P> {
        let named = self.by.values().flat_map(|s| s.people.keys());
        named.filter(|p| self.is_in(p, gone)).cloned().collect()
    }

    /// Whether `next` can come after what `by` signed before: newer, and no removal left out.
    pub fn follows(&self, by: &K, next: &Statement<K, P>) -> bool {
        self.by.get(by).is_none_or(|held| {
            let kept =
                |(p, s): (&P, &Stand<K>)| s.out_at <= next.people.get(p).map_or(0, |n| n.out_at);
            next.seq > held.seq && held.people.iter().all(kept)
        })
    }

    /// Takes what `by` signed; `false` if it is not newer. Every removal it ever stated is
    /// kept, whether a newer statement leaves it out or an older one comes after it.
    pub fn take(&mut self, by: K, next: Statement<K, P>) -> bool {
        let Some(held) = self.by.remove(&by) else {
            self.by.insert(by, next);
            return true;
        };
        let newer = next.seq > held.seq;
        let equal = next.seq == held.seq;
        let (mut last, other) = if newer { (next, held) } else { (held, next) };
        if equal {
            // Two of the same number: only what both say counts, whichever came first.
            for (person, stand) in &mut last.people {
                let same = other.people.get(person).and_then(|s| s.read.as_ref());
                let read = stand.read.take().zip(same);
                stand.read = read.map(|(read, same)| common(read, same));
            }
        }
        for (person, stand) in other.people.into_iter().filter(|(_, s)| s.out_at > 0) {
            let now = last.people.entry(person).or_default();
            now.out_at = now.out_at.max(stand.out_at);
        }
        self.by.insert(by, last);
        newer
    }

    /// `me` lets `ins` in, having read every removal of them held here, and takes `outs` out.
    /// `now` becomes the statement's number unless an earlier one is higher.
    pub fn decide(&mut self, me: &K, ins: &BTreeSet<P>, outs: &BTreeSet<P>, now: u64) {
        let held = self.by.get(me);
        let seq = held.map_or(now, |h| now.max(h.seq.saturating_add(1)));
        let mut people = held.map(|h| h.people.clone()).unwrap_or_default();
        // Somebody taken out since is not let in by repeating what was said before.
        people.retain(|person, stand| {
            if !self.lets_in(me, person) {
                stand.read = None;
            }
            stand.read.is_some() || stand.out_at > 0
        });
        for person in ins {
            let read = self.removals(me, person).map(|(k, at)| (k.clone(), at));
            people.entry(person.clone()).or_default().read = Some(read.collect());
        }
        for person in outs {
            let stand = Stand {
                read: None,
                out_at: seq,
            };
            people.insert(person.clone(), stand);
        }
        self.by.insert(me.clone(), Statement { seq, people });
    }

    /// `me` takes back that it let `people` in. They are not taken out by it either.
    pub fn withdraw(&mut self, me: &K, people: &BTreeSet<P>, now: u64) {
        self.decide(me, &BTreeSet::new(), &BTreeSet::new(), now);
        if let Some(own) = self.by.get_mut(me) {
            let back = own.people.iter_mut().filter(|(p, _)| people.contains(p));
            back.for_each(|(_, stand)| stand.read = None);
            own.people.retain(|_, s| s.read.is_some() || s.out_at > 0);
        }
    }

    /// Bounds what is kept of `by` once it is more than `max` people: a removal of somebody whom
    /// no other Device lets in is dropped. Only a thief with the node's help gets there.
    pub fn trim(&mut self, by: &K, max: usize) {
        if self.by.get(by).is_none_or(|s| s.people.len() <= max) {
            return;
        }
        let others = self.by.iter().filter(|(k, _)| *k != by);
        let people = others.flat_map(|(_, s)| &s.people);
        let let_in = people.filter(|(_, s)| s.read.is_some());
        let let_in: BTreeSet<P> = let_in.map(|(p, _)| p.clone()).collect();
        if let Some(theirs) = self.by.get_mut(by) {
            theirs
                .people
                .retain(|p, s| s.read.is_some() || let_in.contains(p));
        }
    }

    /// Whom `by` took out, another Device has let in, and who is not in now.
    pub fn removed_by(&self, by: &K, gone: Gone<'_, K>) -> BTreeSet<P> {
        let others = || self.by.iter().filter(|(k, _)| *k != by);
        let let_in =
            |p: &P| others().any(|(_, s)| s.people.get(p).is_some_and(|s| s.read.is_some()));
        let theirs = self.by.get(by).into_iter().flat_map(|s| &s.people);
        theirs
            .filter(|(p, s)| s.out_at > 0 && let_in(p) && !self.is_in(p, gone))
            .map(|(p, _)| p.clone())
            .collect()
    }
}
