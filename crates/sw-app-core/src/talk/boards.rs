//! What each machine's agents say they are working on. A board replaces the one before it and
//! ends by itself, so a machine that vanished stops being shown.

use std::collections::BTreeMap;

use citadel_app_sdk_types::calls::conversation::{
    CONVERSATION_MAX_ENTRIES, ConversationAside, ConversationBot, ConversationItem,
    ConversationLine,
};
use sw_protocol::payload::WorkItem;

use super::devices::Devices;
use super::faces::line;
use super::ports::Now;
use super::words;

/// Files named on one item; more are counted.
const FILES: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub at_ms: u64,
    pub exp_ms: u64,
    pub items: Vec<WorkItem>,
}

/// By the machine's `kid`.
#[derive(Debug, Clone, Default)]
pub struct Boards(BTreeMap<String, Board>);

impl Boards {
    pub fn put(&mut self, kid: String, board: Board) {
        let newer = |held: &Board| held.at_ms > board.at_ms;
        if !self.0.get(&kid).is_some_and(newer) {
            self.0.insert(kid, board);
        }
    }

    /// What `agent` on the machine `kid` says it works on now.
    pub fn says(&self, kid: &str, agent: &str, now: Now) -> Option<&str> {
        let board = self.0.get(kid).filter(|b| b.exp_ms > now.ms)?;
        let item = board.items.iter().find(|i| i.agent == agent)?;
        Some(item.summary.as_str())
    }

    /// `dressed`: the page draws bots, so each item says whose it is.
    pub fn aside(&self, devices: &Devices, now: Now, dressed: bool) -> ConversationAside {
        let current = self
            .0
            .iter()
            .filter(|(kid, b)| b.exp_ms > now.ms && !devices.is_signed_out(kid));
        let items = current.flat_map(|(kid, b)| {
            let machine = devices.name(kid);
            let bot = move |i: &WorkItem| dressed.then(|| super::look::bot(kid, &i.agent));
            b.items.iter().map(move |i| item(&machine, i, bot(i)))
        });
        ConversationAside {
            heading: "Work".into(),
            items: items.take(CONVERSATION_MAX_ENTRIES).collect(),
            empty: "No agent says what it is working on now.".into(),
        }
    }
}

fn item(machine: &str, i: &WorkItem, bot: Option<ConversationBot>) -> ConversationItem {
    let place = match &i.branch {
        Some(branch) => format!("{}, {branch}", i.repo),
        None => i.repo.clone(),
    };
    let mut lines = vec![line(&i.summary).into(), line(&place).into()];
    if !i.files.is_empty() {
        let named: Vec<String> = i.files.iter().take(FILES).cloned().collect();
        let more = i.files.len() - named.len();
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        lines.push(line(&format!("{}{more}", named.join(", "))).into());
    }
    lines.push(words::when("since", i.since));
    lines.retain(|l: &ConversationLine| !l.text.is_empty());
    ConversationItem {
        title: line(&format!("{machine} · {}", i.agent)),
        lines,
        bot,
    }
}
