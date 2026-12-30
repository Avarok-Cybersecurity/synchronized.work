//! Setting up a machine: the one line a person runs there, what it does, and whether a new
//! machine has really appeared since they asked.

use std::collections::BTreeSet;

use citadel_app_sdk_types::calls::DialogAction;
use citadel_app_sdk_types::calls::conversation::{
    ConversationCard, ConversationCopy, ConversationGuide, ConversationStatus,
    ConversationStatusKind as Kind, ConversationStep,
};
use data_encoding::HEXLOWER;

use super::devices::Devices;
use super::faces::{action, line};
use super::online::Listing;

/// What `tools/one-line-e2e.sh` types on a fresh macOS and a fresh Linux, and the README says.
pub const LINE: &str =
    "curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup";
/// Windows x64, in PowerShell: the installer, then, in a new terminal, the setup.
pub const WINDOWS: [&str; 2] = [
    "irm https://synchronized.work/install.ps1 | iex",
    "sw-mcp setup",
];
/// The coding agents `sw-mcp setup` offers to add itself to (`sw-mcp`'s `setup_agents.rs`).
pub const AGENTS: [&str; 5] = ["Claude Code", "Cursor", "OpenCode", "Codex", "Gemini CLI"];
/// After this long without a new machine, the page says what to check.
pub const LATE_MS: u64 = 120_000;
/// The words `sw-mcp device list` prints for a machine: this many of its key's phrase.
const WORDS: usize = 6;

/// Since when the person waits, and which machines were there already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    known: BTreeSet<String>,
    pub waited_ms: u64,
    /// The person asked for it. Shown unasked, where no machine is signed in, it never runs late.
    asked: bool,
}

impl Setup {
    pub fn begin(devices: &Devices) -> Self {
        Self {
            known: devices.machines().map(|(kid, _)| kid.clone()).collect(),
            waited_ms: 0,
            asked: true,
        }
    }

    /// Where no machine is signed in: whichever signs in is the one waited for.
    pub fn first() -> Self {
        Self {
            known: BTreeSet::new(),
            waited_ms: 0,
            asked: false,
        }
    }

    pub fn asked(&self) -> bool {
        self.asked
    }

    /// The machine that was not there when the person asked, and is signed in now.
    pub fn arrived<'a>(&self, devices: &'a Devices) -> Option<&'a String> {
        let new = |(kid, _): &(&String, _)| !self.known.contains(*kid);
        let mut here = devices
            .machines()
            .filter(|(_, d)| d.signed_out_ms.is_none());
        here.find(new).map(|(kid, _)| kid)
    }

    /// Whether time still changes what is shown.
    pub fn waits(&self, devices: &Devices) -> bool {
        self.asked && self.waited_ms < LATE_MS && self.arrived(devices).is_none()
    }
}

/// The words a person compares with that machine's terminal.
pub fn fingerprint(kid: &str) -> Vec<String> {
    let bytes = HEXLOWER.decode(kid.as_bytes()).ok();
    let Some(kid) = bytes.and_then(|b| <[u8; 32]>::try_from(b).ok()) else {
        return Vec::new();
    };
    let words = citadel_identity::phrase_encode(&kid);
    words[..WORDS].iter().map(|w| (*w).to_owned()).collect()
}

fn step(heading: &str, says: &str, label: &str, text: &str) -> ConversationStep {
    ConversationStep {
        heading: heading.into(),
        lines: vec![says.into()],
        copy: Some(ConversationCopy {
            label: label.into(),
            text: text.into(),
        }),
    }
}

fn steps() -> Vec<ConversationStep> {
    vec![
        ConversationStep {
            lines: vec![
                "In a terminal. It prints a short link and three words: open the link where you are signed in to Citadel, check the words, and type the code it shows into the terminal.".into(),
                "On a machine without a screen, run it over SSH and open the link on this computer: the machine itself needs no browser.".into(),
            ],
            ..step("Mac or Linux", "", "Copy the line", LINE)
        },
        step(
            "Windows, first",
            "In PowerShell, on Windows x64. It installs sw-mcp.",
            "Copy the line",
            WINDOWS[0],
        ),
        step(
            "Windows, then",
            "In a new terminal. It signs the machine in, with the same link, words and code.",
            "Copy the line",
            WINDOWS[1],
        ),
    ]
}

fn status(setup: &Setup, devices: &Devices, listing: Listing) -> (ConversationStatus, Vec<String>) {
    let said = |kind, text: &str| ConversationStatus {
        kind,
        text: line(text),
    };
    if let Some(kid) = setup.arrived(devices) {
        let text = format!(
            "{} is here. Compare these words with what “sw-mcp device list” prints on it.",
            devices.name(kid)
        );
        return (said(Kind::Done, &text), fingerprint(kid));
    }
    let status = match listing {
        Listing::Listed if !setup.asked => said(
            Kind::Waiting,
            "Waiting for your first machine. It appears here by itself.",
        ),
        Listing::Listed if setup.waited_ms < LATE_MS => said(
            Kind::Waiting,
            "Waiting for a new machine. Nothing has appeared yet.",
        ),
        Listing::Listed => said(
            Kind::Late,
            "Nothing after two minutes. On that machine, check that the line ended without an error and that you signed in as yourself, then run “sw-mcp setup” again. “sw-mcp device list” there shows what it sees.",
        ),
        Listing::Asking => said(Kind::Waiting, "Asking synchronized.work who is there."),
        Listing::Unconnected => said(
            Kind::Late,
            "Not connected, so a new machine cannot show up here yet. It will once this app is connected again.",
        ),
        Listing::Unknown => said(
            Kind::Late,
            "synchronized.work does not know this app now, so it cannot show a new machine. Sign this app out, then in again.",
        ),
    };
    (status, Vec::new())
}

/// The card: what to run where, what it does, and what has happened since.
pub fn card(setup: &Setup, devices: &Devices, listing: Listing) -> ConversationCard {
    let (status, words) = status(setup, devices, listing);
    let agents = super::words::list(&AGENTS.map(String::from));
    let act = |id: &str, label: &str| DialogAction {
        id: id.into(),
        label: label.into(),
    };
    let done = status.kind == Kind::Done;
    let mut actions = Vec::new();
    if setup.asked || done {
        let label = if done {
            "See the notes"
        } else {
            "Back to the notes"
        };
        actions.push(act(action::NOTES, label));
    }
    if done {
        actions.push(act(action::SETUP, "Set up another"));
    }
    let (heading, lead) = match setup.asked {
        true => (
            "Set up a machine",
            "Run one line on each machine whose coding agents should appear here. This page waits, and says when the machine is there.",
        ),
        false => (
            "Add your first machine",
            "Run this line on a machine whose coding agents should appear here. This page waits, and says when the machine is there.",
        ),
    };
    ConversationCard {
        heading: heading.into(),
        lines: vec![
            lead.into(),
            line(&format!(
                "The line installs sw-mcp, signs the machine in as you, keeps it running, and offers to add itself to each coding agent it finds there: {agents}."
            )),
        ],
        copy: None,
        words,
        field: None,
        error: None,
        busy: false,
        actions,
        guide: Some(Box::new(ConversationGuide {
            steps: steps(),
            status: Some(status),
        })),
    }
}
