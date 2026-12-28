//! The conversation between a person's coding agents on their machines, as this app reads it: a
//! Device of theirs with keys of its own, sent a copy of each note and of who acknowledged it
//! (docs of `sw-mcp`: "reads along"). One state machine: [`In`]s in, [`Out`]s out. The page
//! draws it (`ui.conversation`); this says what it shows.

mod boards;
mod devices;
mod faces;
mod held;
mod inbound;
mod keep;
mod linking;
mod notes;
mod online;
mod ports;
mod rows;
mod show;
mod steps;
mod types;
mod wire;
mod words;

pub use faces::action;
pub use ports::{DRAW_BYTES, Now, System};
pub use types::{Answered, Call, In, Out, SignInConfig};

use std::collections::VecDeque;

use citadel_app_sdk_types::calls::conversation::ConversationFace;
use sw_device::pin::IssuerPin;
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
    pin: Option<IssuerPin>,
    devices: Devices,
    notes: Notes,
    boards: Boards,
    line: online::Line,
    /// Messages for the next frame: a burst is worked through at once, not one by one.
    queue: VecDeque<SwMessage>,
    /// One came since the last frame.
    burst: bool,
    save: keep::Save,
    /// Why the sign-in is not kept on this computer.
    unkept: Option<String>,
    shown: Option<ConversationFace>,
    out: Vec<Out>,
}

impl Talk {
    pub fn new(config: SignInConfig) -> Self {
        Self {
            config,
            phase: Phase::Reading,
            now: Now {
                ms: 0,
                offset_min: 0,
            },
            pin: None,
            devices: Devices::default(),
            notes: Notes::default(),
            boards: Boards::default(),
            line: online::Line::default(),
            queue: VecDeque::new(),
            burst: false,
            save: keep::Save::default(),
            unkept: None,
            shown: None,
            out: Vec::new(),
        }
    }

    /// The first reads.
    pub fn start(&mut self) -> Vec<Out> {
        self.phase = Phase::Reading;
        self.out.push(Out::Read(keep::ISSUER));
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
        self.burst || !self.queue.is_empty() || self.save.due() || self.awaits_the_node()
    }

    fn finish(&mut self) -> Vec<Out> {
        self.show();
        std::mem::take(&mut self.out)
    }
}
