//! The conversation between a person's coding agents on their machines, as this app reads it: a
//! Device of theirs with keys of its own, sent a copy of each note and of who acknowledged it
//! (docs of `sw-mcp`: "reads along"). One state machine: [`In`]s in, [`Out`]s out. The page
//! draws it (`ui.conversation`); this says what it shows.

mod board;
mod boards;
mod devices;
mod faces;
mod held;
mod inbound;
mod keep;
mod linking;
mod look;
mod notes;
mod online;
mod ports;
mod rows;
mod setup;
mod show;
mod steps;
mod tasks;
mod types;
mod wire;
mod words;
mod writing;

pub use faces::{AUDIENCE, action};
pub use ports::{DRAW_BYTES, Now, System};
pub use setup::{AGENTS, LATE_MS, LINE, WINDOWS, fingerprint};
pub use types::{Answered, In, Out, SignInConfig};

pub use tasks::aside as tasks;

use std::collections::VecDeque;

use citadel_app_sdk_types::calls::conversation::{
    ConversationAside, ConversationCard, ConversationFace, ConversationLook,
};
use sw_protocol::signed::SwMessage;

use boards::Boards;
use devices::Devices;
use faces::Without;
use held::Held;
use linking::Linking;
use notes::Notes;

#[derive(Debug)]
enum Phase {
    /// What was kept is being read.
    Reading,
    Unreadable(String),
    /// Signed out, but what was kept is still on the computer.
    Undeleted(String),
    Without(Without, Option<String>),
    Linking(Box<Linking>),
    Signed {
        held: Box<Held>,
        leaving: bool,
    },
}

#[derive(Debug)]
pub struct Talk {
    config: SignInConfig,
    phase: Phase,
    now: Now,
    devices: Devices,
    notes: Notes,
    boards: Boards,
    /// The linked project's open tasks, where there is one.
    tasks: Option<ConversationAside>,
    /// What the project's board shows in the tree's place (`In::Board`).
    board: Option<Box<ConversationCard>>,
    line: online::Line,
    sending: Vec<writing::Sending>,
    /// Messages for the next frame: a burst is worked through at once, not one by one.
    queue: VecDeque<SwMessage>,
    /// One came since the last frame.
    burst: bool,
    save: keep::Save,
    /// Why the sign-in is not kept on this computer.
    unkept: Option<String>,
    /// The page draws looks (`AppContext::has_look`).
    dressed: bool,
    page: look::Page,
    /// The person is setting a machine up, and since when.
    setup: Option<setup::Setup>,
    /// The first machine's line was shown unasked, and no machine has been there since.
    offered: bool,
    shown: Option<(ConversationFace, Option<Box<ConversationLook>>)>,
    out: Vec<Out>,
}

impl Talk {
    pub fn new(config: SignInConfig) -> Self {
        Self {
            config,
            phase: Phase::Reading,
            now: Now { ms: 0 },
            devices: Devices::default(),
            notes: Notes::default(),
            boards: Boards::default(),
            tasks: None,
            board: None,
            line: online::Line::default(),
            sending: Vec::new(),
            queue: VecDeque::new(),
            burst: false,
            save: keep::Save::default(),
            unkept: None,
            dressed: false,
            page: look::Page::default(),
            setup: None,
            offered: false,
            shown: None,
            out: Vec::new(),
        }
    }

    /// Whether the page draws looks: without, the conversation is said as it always was.
    #[must_use]
    pub fn dressed(mut self, dressed: bool) -> Self {
        self.dressed = dressed;
        self
    }

    /// The first reads.
    pub fn start(&mut self) -> Vec<Out> {
        self.phase = Phase::Reading;
        self.out.push(Out::Read(keep::DEVICE));
        self.finish()
    }

    /// Whether this app is a Device of the person's; `None` while that is being read.
    pub fn is_signed_in(&self) -> Option<bool> {
        match self.phase {
            Phase::Reading => None,
            Phase::Signed { .. } => Some(true),
            _ => Some(false),
        }
    }

    pub fn wants_frames(&self) -> bool {
        let setup = (self.setup.as_ref()).is_some_and(|s| s.waits(&self.devices));
        let waits = self.awaits_the_node() || self.awaits_a_receipt() || setup;
        self.burst || !self.queue.is_empty() || self.save.due() || waits
    }

    fn finish(&mut self) -> Vec<Out> {
        self.show();
        std::mem::take(&mut self.out)
    }
}
