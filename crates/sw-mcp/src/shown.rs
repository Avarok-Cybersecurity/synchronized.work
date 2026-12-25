//! What `sw-mcp project show` publishes about a checkout (pure). The node can read all of it, so
//! by default it says that somebody works, and how far they are, but not on what.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sw_model::Lane;

/// One shown repository of this Device, as `projects.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownAs {
    /// The Task the daemon keeps for it.
    pub task: String,
    /// Its title: the words the user chose.
    pub label: String,
    /// Whether each agent's summary and branch are published too.
    pub summaries: bool,
}

/// What the user asks to be shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wanted {
    pub label: String,
    pub summaries: bool,
    /// A name for the whole project, instead of its id; `None` leaves it as it is.
    pub board: Option<String>,
}

/// Show the checkout of `repo` in `project`, or, without `wanted`, stop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShowIn {
    pub project: String,
    pub repo: String,
    pub wanted: Option<Wanted>,
}

/// How far an agent says it is: bare numbers, never what they count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub done: u32,
    pub total: u32,
}

impl Counts {
    pub fn new(done: u32, total: u32) -> Result<Self, String> {
        if total == 0 || done > total {
            return Err("done is 0 to total, and total at least 1".into());
        }
        Ok(Self { done, total })
    }

    pub fn percent(self) -> u32 {
        let percent = u64::from(self.done) * 100 / u64::from(self.total);
        u32::try_from(percent).unwrap_or(100)
    }
}

/// One agent now working in the checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Working {
    pub agent: String,
    pub branch: Option<String>,
    pub summary: String,
}

/// What the daemon knows of one shown checkout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub working: Vec<Working>,
    /// By agent, also of those that have just finished.
    pub counts: BTreeMap<String, Counts>,
    /// When an agent last announced, reported or released something.
    pub last_ms: Option<u64>,
}

impl Activity {
    fn total(&self) -> Option<Counts> {
        let mut all = self.counts.values().copied();
        let first = all.next()?;
        Some(all.fold(first, |a, b| Counts {
            done: a.done.saturating_add(b.done),
            total: a.total.saturating_add(b.total),
        }))
    }

    /// Working while an agent is; else done if all that was counted is, and waiting if not.
    pub fn lane(&self) -> Lane {
        if !self.working.is_empty() {
            return Lane::Running;
        }
        match self.total() {
            Some(c) if c.done == c.total => Lane::Done,
            _ => Lane::Waiting,
        }
    }

    /// The progress line, exactly as it is published.
    pub fn line(&self, shown: &ShownAs) -> String {
        let mut parts = Vec::new();
        if let Some(c) = self.total() {
            parts.push(format!("{} of {} done ({}%)", c.done, c.total, c.percent()));
        }
        parts.push(match self.last_ms {
            Some(at) => format!("last active {}", clock(at)),
            None => "no activity yet".into(),
        });
        if shown.summaries {
            for w in &self.working {
                let branch = w.branch.as_deref().unwrap_or("no branch");
                parts.push(format!("{} [{branch}]", w.summary));
            }
        }
        parts.join(" · ")
    }
}

const STEP_MS: u64 = 5 * 60 * 1000;

/// The UTC time of day, to five minutes: enough to see that it moves, too little to log hours by.
fn clock(at_ms: u64) -> String {
    let minutes = at_ms / STEP_MS * 5 % (24 * 60);
    format!("{:02}:{:02} UTC", minutes / 60, minutes % 60)
}

/// The name viewers see for this Device's work on `task`.
pub fn agent_name(device: &str, task: &str) -> String {
    let tag: String = task.chars().take(4).collect();
    format!("{device}-{tag}")
}

/// Everything that is published for a checkout, in words, for the user to read first.
pub fn publishes(shown: &ShownAs, device: &str, project: Option<&str>) -> Vec<String> {
    let mut all = Vec::new();
    if let Some(name) = project {
        all.push(format!("the project's name: \"{name}\""));
    }
    all.push(format!("the label you chose: \"{}\"", shown.label));
    all.push(format!(
        "this machine's name: \"{}\"",
        agent_name(device, &shown.task)
    ));
    all.push("whether an agent works here now, waits, or is done".into());
    all.push("when an agent was last active, to five minutes".into());
    all.push("bare counts an agent reports, such as \"3 of 7 done (42%)\"".into());
    if shown.summaries {
        all.push("each agent's one-line summary and its branch, as text".into());
    }
    all
}

/// What stays on this machine and with those who may read sealed announcements.
pub fn withholds(shown: &ShownAs) -> &'static str {
    if shown.summaries {
        "the repository's name, file names, and notes"
    } else {
        "the repository's name, branches, file names, summaries, and notes"
    }
}
