//! What changed since the page was last told, and nothing else.

use citadel_app_sdk_types::calls::conversation::ConversationFace;

use super::faces::{self, Around};
use super::rows::row;
use super::{Out, Phase, Talk, words};

/// Rows the page takes at once, puts and removals alike, and few enough for one message.
const ROWS_AT_ONCE: usize = 25;

impl Talk {
    pub(super) fn show(&mut self) {
        let face = self.face();
        if self.shown.as_ref() != Some(&face) {
            self.shown = Some(face.clone());
            self.out.push(Out::Show(Box::new(face)));
        }
        let (mut put, mut gone) = (Vec::new(), Vec::new());
        for id in self.notes.take_changed() {
            match self.notes.get(&id) {
                Some(n) => put.push(row(&id, n, &self.devices, self.now)),
                None => gone.push(id),
            }
        }
        // Removals first: the page never holds more than it may.
        for gone in gone.chunks(ROWS_AT_ONCE) {
            self.out.push(Out::Rows {
                put: Vec::new(),
                gone: gone.to_vec(),
            });
        }
        for put in put.chunks(ROWS_AT_ONCE) {
            self.out.push(Out::Rows {
                put: put.to_vec(),
                gone: Vec::new(),
            });
        }
    }

    /// The page forgot what it was shown (the canvas was shown in its place): all of it again.
    pub fn show_again(&mut self) -> Vec<Out> {
        self.shown = None;
        self.notes.all_changed();
        self.finish()
    }

    fn face(&self) -> ConversationFace {
        ConversationFace::Card(match &self.phase {
            Phase::Reading => faces::loading(),
            Phase::Unreadable(why) => faces::unreadable(why),
            Phase::Undeleted(why) => faces::undeleted(why),
            Phase::Without(why, error) => faces::sign_in(why, error.as_deref()),
            Phase::Linking(l) => faces::code(l),
            Phase::Signed { leaving: true, .. } => {
                faces::leaving(&self.config.device_name, self.notes.len())
            }
            Phase::Signed { held, .. } => {
                return ConversationFace::View(faces::view(Around {
                    devices: &self.devices,
                    now: self.now,
                    since_ms: held.since_ms,
                    notice: self.notice(),
                    reconnect: self.line.down.is_some(),
                    composer: self.composer(),
                    asides: [self.boards.aside(&self.devices, self.now)]
                        .into_iter()
                        .chain(self.tasks.clone())
                        .collect(),
                }));
            }
        })
    }

    fn notice(&self) -> Option<String> {
        if self.line.cid().is_none() {
            let last = self.line.updated_ms;
            let last = last.map(|at| format!("Last updated {}.", words::when(at, self.now)));
            let said = ["Not connected.".to_owned()].into_iter();
            let said: Vec<String> = said.chain(self.line.down.clone()).chain(last).collect();
            return Some(said.join(" "));
        }
        if let Some(why) = &self.unkept {
            return Some(format!(
                "This computer did not keep the sign-in ({why}). Closing the app signs it out."
            ));
        }
        self.is_unknown().then(|| {
            "synchronized.work does not know this app now. Sign it out, then in again.".into()
        })
    }
}
