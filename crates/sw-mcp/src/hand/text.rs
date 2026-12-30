//! What is said about a hand-off, as the text of an ordinary sealed note: a line for a reader who
//! knows nothing of hand-offs, then one `name: "value"` line for each field, with the value as
//! JSON so that nothing written in it can pass for another line. Two references carry what it is
//! about, `sw-hand:<name>`, and what is said, `sw-step:<step>:<turn>:<time>`. Only those move a
//! hand-off.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sw_model::handoff::{Step, handoff_limits};
use sw_model::secrets::resembles_secret;
use sw_protocol::payload::PadText;
use sw_protocol::payload::pad::pad_limits;

const HAND: &str = "sw-hand:";
const STEP: &str = "sw-step:";
/// Hex digits of a hand-off's name.
const NAME_LEN: usize = 24;
const KID_LEN: usize = 64;

/// The job, as the agent that offers it wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brief {
    pub goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known: Option<String>,
    /// `sw_model::work::repo_key` of the checkout [`Self::files`] are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// How much time or money it may take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_to_touch: Option<String>,
    pub done_means: String,
    pub answer_by_ms: u64,
    pub quiet_minutes: u64,
    /// The machine it is for, by its key's id, and the agent there.
    pub for_machine: String,
    pub for_agent: String,
}

/// Who listens for an agent's notes on its machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Listens {
    /// It is shown an offer as it arrives.
    AtOnce,
    /// It runs, and sees an offer when it looks.
    WhenItLooks,
    /// Nobody of that name runs there.
    NotRunning,
}

/// What a machine says by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "says", rename_all = "snake_case", deny_unknown_fields)]
pub enum Report {
    Arrived {
        listens: Listens,
        looked_ms: Option<u64>,
    },
    Quiet {
        since_ms: u64,
        session_open: bool,
    },
    /// Answers the ping of that id.
    Here {
        ping: String,
    },
}

/// Anything said after the offer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Said {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// What whoever took it observed: commands and their output, files and lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<String>,
    /// What it only supposes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guessed: Vec<String>,
    /// Its own word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<Report>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Content {
    Brief(Brief),
    Said(Said),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub hand: String,
    pub step: Step,
    pub turn: u32,
    pub at: u64,
    pub content: Content,
}

/// Whether a reference already speaks of a hand-off, which only this module writes.
pub fn names_a_hand_off(refs: &[String]) -> bool {
    refs.iter()
        .any(|r| r.starts_with(HAND) || r.starts_with(STEP))
}

fn is_hex(text: &str, len: usize) -> bool {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    text.len() == len && text.bytes().all(hex)
}

fn lines(content: &Content) -> Result<String, String> {
    let fields = match serde_json::to_value(content).map_err(|e| e.to_string())? {
        Value::Object(fields) => fields,
        _ => return Err("a hand-off's text has named fields".into()),
    };
    let lines = fields.iter().map(|(k, v)| format!("\n{k}: {v}"));
    Ok(lines.collect())
}

fn strings<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(all) => all.iter().for_each(|v| strings(v, out)),
        Value::Object(all) => all.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

impl Brief {
    pub fn quiet_ms(&self) -> u64 {
        self.quiet_minutes.saturating_mul(60_000)
    }
}

impl Content {
    /// Refuses what must not leave this machine or would not fit.
    pub fn check(&self) -> Result<(), String> {
        let value = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let mut all = Vec::new();
        strings(&value, &mut all);
        // The machine's key id is long and looks random, and is no secret.
        if let Self::Brief(b) = self {
            all.retain(|s| *s != b.for_machine);
        }
        if let Some(what) = all.iter().find_map(|s| resembles_secret(s)) {
            return Err(format!(
                "not sent: a part of it looks like {what}, and secrets are never handed off. Leave it out, or reword what only looks like one. If the job needs a secret, say that it does; your user sets it up on the other machine"
            ));
        }
        if let Self::Brief(b) = self {
            if b.goal.len() > handoff_limits::GOAL_BYTES {
                return Err(format!(
                    "the goal is one line of at most {} bytes; put the rest in `known`",
                    handoff_limits::GOAL_BYTES
                ));
            }
            if b.files.len() > handoff_limits::FILES {
                return Err(format!("at most {} files", handoff_limits::FILES));
            }
        }
        Ok(())
    }
}

impl Message {
    /// The note's text; `about` is its first line.
    pub fn to_text(&self, about: &str) -> Result<PadText, String> {
        let body = format!("{about}{}", lines(&self.content)?);
        if body.len() > pad_limits::TEXT_BYTES {
            return Err(format!(
                "it is {} bytes and a note holds {}; shorten it, and name files or commits instead of quoting them",
                body.len(),
                pad_limits::TEXT_BYTES
            ));
        }
        let refs = vec![
            format!("{HAND}{}", self.hand),
            format!("{STEP}{}:{}:{}", self.step.name(), self.turn, self.at),
        ];
        Ok(PadText { body, refs })
    }

    /// What a note says about a hand-off, or `None` for any other note, also for one that only
    /// looks like it.
    pub fn of(body: &str, refs: &[String]) -> Option<Self> {
        let one = |prefix: &str| {
            let mut found = refs.iter().filter_map(|r| r.strip_prefix(prefix));
            found.next().filter(|_| found.next().is_none())
        };
        let hand = one(HAND)?;
        let mut said = one(STEP)?.split(':');
        let step = Step::parse(said.next()?)?;
        let (turn, at) = (said.next()?.parse().ok()?, said.next()?.parse().ok()?);
        if said.next().is_some() || !is_hex(hand, NAME_LEN) {
            return None;
        }
        let mut fields = Map::new();
        for line in body.split('\n').skip(1) {
            let (key, value) = line.split_once(": ")?;
            let value: Value = serde_json::from_str(value).ok()?;
            if fields.insert(key.to_owned(), value).is_some() {
                return None;
            }
        }
        let fields = Value::Object(fields);
        let content = if step == Step::Offered {
            let brief: Brief = serde_json::from_value(fields).ok()?;
            Content::Brief(is_hex(&brief.for_machine, KID_LEN).then_some(brief)?)
        } else {
            Content::Said(serde_json::from_value(fields).ok()?)
        };
        Some(Self {
            hand: hand.to_owned(),
            step,
            turn,
            at,
            content,
        })
    }
}
