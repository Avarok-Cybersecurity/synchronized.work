//! The notes between this Person's machines, with who acknowledged each: what the conversation
//! shows, and what this app keeps on the member's computer. Only verified ones get in.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ciborium::value::Value;
use sw_model::Cid;

use super::wire::{List, maybe, number, text};

/// Notes kept: the newest. The page holds more rows, so no kept one is ever missing there.
pub const KEPT: usize = 300;
/// Acknowledgements that came before their note, which may still come.
const EARLY: usize = 64;
/// Acknowledgements of one note: as many as Devices it may be sealed to.
const ANSWERS: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    None,
    Text(String),
    /// It has one, sealed to others only.
    Sealed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub by: String,
    pub agent: Option<String>,
    pub at_ms: u64,
    pub reply: Reply,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The Device that wrote it, by `kid`.
    pub from: String,
    pub agent: Option<String>,
    /// Written in this app.
    pub own: bool,
    /// The accounts it was sealed to.
    pub to: Vec<Cid>,
    /// The agents it names: the first eight digits of their Device's `kid`, and their name.
    pub agents: Vec<(String, String)>,
    pub at_ms: u64,
    pub exp_ms: u64,
    pub text: String,
    pub answers: Vec<Answer>,
}

/// By id, in hexadecimal.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    notes: BTreeMap<String, Note>,
    early: VecDeque<(String, Answer)>,
    /// Whose rows changed since they were last taken, gone ones among them.
    changed: BTreeSet<String>,
}

impl Notes {
    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.get(id)
    }

    pub fn len(&self) -> usize {
        self.notes.len()
    }

    /// Whether it is new.
    pub fn insert(&mut self, id: &str, mut note: Note) -> bool {
        if self.notes.contains_key(id) {
            return false;
        }
        self.early.retain(|(of, answer)| {
            let its = of == id;
            if its {
                note.answers.push(answer.clone());
            }
            !its
        });
        self.notes.insert(id.to_owned(), note);
        self.changed.insert(id.to_owned());
        while self.notes.len() > KEPT {
            let oldest = self.notes.iter().min_by_key(|(_, n)| n.at_ms);
            let Some(oldest) = oldest.map(|(id, _)| id.clone()) else {
                break;
            };
            self.remove(&oldest);
        }
        true
    }

    pub fn remove(&mut self, id: &str) {
        if self.notes.remove(id).is_some() {
            self.changed.insert(id.to_owned());
        }
    }

    /// One Device answers a note once; the first answer stands.
    pub fn answer(&mut self, id: &str, answer: Answer) -> bool {
        let Some(note) = self.notes.get_mut(id) else {
            if self.early.len() == EARLY {
                self.early.pop_front();
            }
            self.early.push_back((id.to_owned(), answer));
            return false;
        };
        let known = note.answers.iter().any(|a| a.by == answer.by);
        if known || note.answers.len() == ANSWERS {
            return false;
        }
        note.answers.push(answer);
        self.changed.insert(id.to_owned());
        true
    }

    /// Every row is to be drawn again: a name, a Device or the day changed.
    pub fn all_changed(&mut self) {
        self.changed.extend(self.notes.keys().cloned());
    }

    pub fn take_changed(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.changed)
    }

    /// Forgets everything; every row is gone.
    pub fn clear(&mut self) {
        self.all_changed();
        self.notes.clear();
        self.early.clear();
    }

    pub(super) fn to_value(&self) -> Value {
        Value::Array(self.notes.iter().map(|(id, n)| note_value(id, n)).collect())
    }

    /// The same without the oldest `less` notes.
    pub(super) fn without_oldest(&self, less: usize) -> Value {
        let mut newest: Vec<(&String, &Note)> = self.notes.iter().collect();
        newest.sort_by_key(|(_, n)| n.at_ms);
        let kept = newest.into_iter().skip(less);
        Value::Array(kept.map(|(id, n)| note_value(id, n)).collect())
    }

    pub(super) fn from_value(value: Value) -> Option<Self> {
        let notes = value.into_array().ok()?;
        let mut out = Self {
            notes: notes.into_iter().map(note_of).collect::<Option<_>>()?,
            ..Self::default()
        };
        out.all_changed();
        Some(out)
    }
}

fn note_value(id: &str, n: &Note) -> Value {
    let answers = n.answers.iter().map(|a| {
        let reply = match &a.reply {
            Reply::None => Value::Bool(false),
            Reply::Text(t) => Value::Text(t.clone()),
            Reply::Sealed => Value::Bool(true),
        };
        Value::Array(vec![
            Value::Text(a.by.clone()),
            maybe(a.agent.clone()),
            Value::from(a.at_ms),
            reply,
        ])
    });
    let agents = n
        .agents
        .iter()
        .map(|(tag, name)| Value::Array(vec![Value::Text(tag.clone()), Value::Text(name.clone())]));
    Value::Array(vec![
        Value::Text(id.to_owned()),
        Value::Text(n.from.clone()),
        maybe(n.agent.clone()),
        Value::Bool(n.own),
        Value::Array(n.to.iter().map(|c| Value::from(*c)).collect()),
        Value::Array(agents.collect()),
        Value::from(n.at_ms),
        Value::from(n.exp_ms),
        Value::Text(n.text.clone()),
        Value::Array(answers.collect()),
    ])
}

fn note_of(value: Value) -> Option<(String, Note)> {
    let mut f = List::of(value)?;
    let id = text(f.next()?)?;
    let list = |value: Value| value.into_array().ok();
    let note = Note {
        from: text(f.next()?)?,
        agent: f.maybe(text)?,
        own: f.next()?.as_bool()?,
        to: list(f.next()?)?
            .into_iter()
            .map(number)
            .collect::<Option<_>>()?,
        agents: list(f.next()?)?
            .into_iter()
            .map(|pair| {
                let mut p = List::of(pair)?;
                Some((text(p.next()?)?, text(p.next()?)?))
            })
            .collect::<Option<_>>()?,
        at_ms: number(f.next()?)?,
        exp_ms: number(f.next()?)?,
        text: text(f.next()?)?,
        answers: list(f.next()?)?
            .into_iter()
            .map(answer_of)
            .collect::<Option<_>>()?,
    };
    Some((id, note))
}

fn answer_of(value: Value) -> Option<Answer> {
    let mut f = List::of(value)?;
    Some(Answer {
        by: text(f.next()?)?,
        agent: f.maybe(text)?,
        at_ms: number(f.next()?)?,
        reply: match f.next()? {
            Value::Bool(false) => Reply::None,
            Value::Text(t) => Reply::Text(t),
            Value::Bool(true) => Reply::Sealed,
            _ => return None,
        },
    })
}
