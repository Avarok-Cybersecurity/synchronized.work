//! What changed since the page was last told, and nothing else.

use citadel_app_sdk_types::calls::conversation::{
    ConversationComposer, ConversationFace, ConversationLine, ConversationLook,
};

use super::faces::{self, Around, line};
use super::look::{self, Page};
use super::online::Listing;
use super::rows::row;
use super::{Out, Phase, Talk, setup};

/// Rows the page takes at once, puts and removals alike, and few enough for one message.
const ROWS_AT_ONCE: usize = 25;

impl Talk {
    pub(super) fn show(&mut self) {
        self.offer_the_first_machine();
        let face = self.face();
        if self.shown.as_ref() != Some(&face) {
            self.shown = Some(face.clone());
            let (face, look) = face;
            self.out.push(Out::Show(Box::new(face), look));
        }
        let (mut put, mut gone) = (Vec::new(), Vec::new());
        for id in self.notes.take_changed() {
            match self.notes.get(&id) {
                Some(n) => put.push(row(&id, n, &self.devices, self.now, self.dressed)),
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

    /// No machine is signed in, and the node said so: the line to run is what a person needs,
    /// so it is shown without being asked for. Once, until a machine has been there.
    fn offer_the_first_machine(&mut self) {
        let signed = matches!(self.phase, Phase::Signed { leaving: false, .. });
        let alone = self.alone() && self.listing() == Listing::Listed;
        if !alone {
            self.offered &= self.alone();
        } else if self.dressed && signed && self.setup.is_none() && !self.offered {
            (self.offered, self.page) = (true, Page::Bots);
            self.setup = Some(setup::Setup::first());
        }
    }

    /// No machine of the person's is signed in.
    pub(super) fn alone(&self) -> bool {
        let mut machines = self.devices.machines();
        !machines.any(|(_, d)| d.signed_out_ms.is_none())
    }

    /// The page forgot what it was shown (the canvas was shown in its place): all of it again.
    pub fn show_again(&mut self) -> Vec<Out> {
        self.shown = None;
        self.notes.all_changed();
        self.finish()
    }

    fn face(&self) -> (ConversationFace, Option<Box<ConversationLook>>) {
        let outside = |loading| self.dressed.then(|| Box::new(look::outside(loading)));
        if let Some(card) = self.board_card() {
            let mut look = match self.phase {
                Phase::Signed { .. } => self.look(false),
                _ => outside(false),
            };
            look.iter_mut().for_each(|l| l.add = None);
            return (ConversationFace::Card(card), look);
        }
        let card = match &self.phase {
            Phase::Reading => return (ConversationFace::Card(faces::loading()), outside(true)),
            Phase::Unreadable(why) => faces::unreadable(why),
            Phase::Undeleted(why) => faces::undeleted(why),
            Phase::Without(why, error) => {
                let mut card = faces::sign_in(why, error.as_deref());
                if self.dressed && *why == faces::Without::NeverSignedIn {
                    look::welcome(&mut card);
                }
                card
            }
            Phase::Linking(l) => faces::code(l),
            Phase::Signed { leaving: true, .. } => {
                faces::leaving(&self.config.device_name, self.notes.len())
            }
            Phase::Signed { held, .. } => return self.inside(held.since_ms),
        };
        (ConversationFace::Card(card), outside(false))
    }

    /// The page the person is on, dressed.
    fn look(&self, loading: bool) -> Option<Box<ConversationLook>> {
        let known = self.listing() == Listing::Listed || !self.knows_nobody();
        let dress = |page| Box::new(look::inside(page, &self.devices, known, loading));
        self.dressed.then_some(self.page).map(dress)
    }

    /// What a signed-in person sees: the notes, the bots, or how to set a machine up.
    fn inside(&self, since_ms: u64) -> (ConversationFace, Option<Box<ConversationLook>>) {
        let listing = self.listing();
        let nobody = self.knows_nobody();
        // Dressed, a first attempt to connect looks like the question it leads to.
        let connecting = self.dressed && listing == Listing::Unconnected && !self.is_down();
        let loading = nobody && (listing == Listing::Asking || connecting);
        let mut look = self.look(loading);
        if let Some(setup) = &self.setup {
            let mut card = setup::card(setup, &self.devices, listing);
            // Whose it is, where a new person asks: the sentence the notes carry.
            card.lines.push(faces::AUDIENCE.into());
            let first = || Some(Box::new(look::first_machine(&self.devices)));
            let look = if setup.asked() { look } else { first() };
            return (ConversationFace::Card(card), look);
        }
        let work = self.boards.aside(&self.devices, self.now, self.dressed);
        let mut view = faces::view(Around {
            devices: &self.devices,
            since_ms,
            nobody: look::nobody(listing),
            notice: self.notice(),
            // Dressed, it is offered beside what happened.
            reconnect: self.line.down.is_some() && !self.dressed,
            composer: self.composer(),
            asides: [work].into_iter().chain(self.tasks.clone()).collect(),
        });
        if let Some(look) = &mut look {
            if nobody && listing == Listing::Unknown {
                view.notice = None; // the page's empty place says it
                look::answer(look, false);
            } else if view.notice.is_some() {
                look::answer(look, self.is_down() && !self.is_trying());
            }
        }
        if nobody {
            // Nobody to write to: the page offers the setup in the box's place.
            view.composer = ConversationComposer::Absent;
        }
        if self.page == Page::Bots {
            view.parties = look::bots(&self.devices, &self.boards, self.now);
            view.composer = ConversationComposer::Absent;
            view.asides.truncate(1);
            if !nobody {
                view.asides.push(look::machines(&self.devices, listing));
            }
            if view.parties.is_empty() && !nobody {
                view.empty = "No bot has written a note yet. A coding agent appears here with its first one.".into();
            }
        }
        (ConversationFace::View(view), look)
    }

    fn notice(&self) -> Option<ConversationLine> {
        if self.line.cid().is_none() {
            let at_ms = self.line.updated_ms;
            let last = at_ms.map(|_| "Last updated");
            let state = match (self.dressed, self.is_down() && !self.is_trying()) {
                (true, true) => None, // what happened says it
                (true, false) => Some("Connecting to synchronized.work."),
                (false, _) => Some("Not connected."),
            };
            let down = self.line.down.as_deref();
            let down = down.filter(|_| !(self.dressed && self.is_trying()));
            let said = [state, down, last];
            let said: Vec<&str> = said.into_iter().flatten().collect();
            let text = line(&said.join(" "));
            return Some(ConversationLine { text, at_ms });
        }
        if let Some(why) = &self.unkept {
            let said = format!(
                "This computer did not keep the sign-in ({why}). Closing the app signs it out."
            );
            return Some(line(&said).into());
        }
        self.is_unknown().then(|| {
            "synchronized.work does not know this app now. Sign it out, then in again.".into()
        })
    }
}
