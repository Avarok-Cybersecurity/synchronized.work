//! Trying again without being asked: after a failure that may pass, the session is opened anew,
//! each time after a longer pause. Frames are the App's only clock, so they stay on meanwhile.

use super::{App, Effect};
use crate::measure::HostText;
use crate::screen::{AppError, Screen};

/// The pauses before the attempts; the last one repeats.
pub const PAUSES_MS: [u64; 7] = [2_000, 5_000, 15_000, 30_000, 60_000, 120_000, 300_000];

#[derive(Debug, Default)]
pub(super) struct Again {
    /// What failed last, until something else than another attempt follows.
    pub failed: Option<AppError>,
    /// The person asked for the attempt under way.
    pub asked: bool,
    tries: usize,
    left_ms: Option<u64>,
}

impl Again {
    fn follow(&mut self, screen: &Screen) {
        match screen {
            Screen::Error(e) => {
                self.asked = false;
                if self.failed.as_ref() != Some(e) {
                    self.failed = Some(e.clone());
                }
                if !e.may_pass() {
                    self.left_ms = None;
                } else if self.left_ms.is_none() {
                    self.left_ms = Some(PAUSES_MS[self.tries.min(PAUSES_MS.len() - 1)]);
                    self.tries += 1;
                }
            }
            Screen::Connecting => self.left_ms = None,
            Screen::NeedsLink(_) | Screen::Empty(_) | Screen::Live => {
                (self.failed, self.asked, self.left_ms) = (None, false, None);
            }
        }
    }

    /// Whether the pause is over now.
    fn tick(&mut self, ms: u64) -> bool {
        self.left_ms = self.left_ms.map(|left| left.saturating_sub(ms));
        self.left_ms == Some(0)
    }

    pub fn waits(&self) -> bool {
        self.left_ms.is_some()
    }

    /// The other side was heard: the next failure is a new one.
    pub fn heard(&mut self) {
        self.tries = 0;
    }

    pub fn ask(&mut self) {
        (self.asked, self.tries) = (true, 0);
    }
}

impl<M: HostText> App<M> {
    pub(super) fn again_follows(&mut self) {
        self.again.follow(&self.screen);
    }

    pub(super) fn again_tick(&mut self, ms: u64, out: &mut Vec<Effect>) {
        if self.again.tick(ms) {
            self.retry(out);
        }
    }
}
