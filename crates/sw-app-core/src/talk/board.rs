//! The project's board where it is a card of the page's: every state of it but the tree, which the
//! canvas draws. A dressed conversation shows it as one of its sections, so the way to the others
//! stays; and it is what says why there is no connection, where nothing else is there to say.

use citadel_app_sdk_types::calls::DialogAction;
use citadel_app_sdk_types::calls::conversation::ConversationCard;

use super::look::Page;
use super::{Out, Phase, Talk, action};
use crate::next_action::NextAction;

impl Talk {
    pub fn is_dressed(&self) -> bool {
        self.dressed
    }

    /// Shows the project's board from now on, in whichever state it is.
    pub fn show_board(&mut self) -> Vec<Out> {
        (self.page, self.setup) = (Page::Project, None);
        self.show_again()
    }

    /// Shows the conversation again, in the board's place.
    pub fn show_talk(&mut self) -> Vec<Out> {
        self.leave_board();
        self.show_again()
    }

    fn leave_board(&mut self) {
        if self.page == Page::Project {
            self.page = Page::default();
        }
    }

    pub(super) fn board_is(&mut self, board: Option<Box<ConversationCard>>) {
        self.board = board;
        if self.board.is_none() && self.page == Page::Project {
            self.leave_board();
            self.out.push(Out::Board);
        }
    }

    pub(super) fn ask_for_board(&mut self) {
        if self.dressed && self.board.is_some() {
            (self.page, self.setup) = (Page::Project, None);
        } else {
            self.out.push(Out::Board);
        }
    }

    /// The person chose something only the board's card offers, if it did.
    pub(super) fn on_board(&mut self, id: &str, text: &Option<String>) -> bool {
        let Some(action) = NextAction::from_id(id).filter(|_| self.board_card().is_some()) else {
            return false;
        };
        let text = text.clone();
        self.out.push(Out::OnBoard { action, text });
        true
    }

    /// The board's card, while it is what the page shows: because the person is there, or because
    /// there is no connection and no machine is known.
    pub(super) fn board_card(&self) -> Option<ConversationCard> {
        let signed = match self.phase {
            Phase::Reading | Phase::Signed { leaving: true, .. } => return None,
            Phase::Signed { .. } => true,
            _ => false,
        };
        let there = self.page == Page::Project;
        let cut_off = signed && self.is_down() && self.knows_nobody() && self.setup.is_none();
        let shown = self.dressed && (there || cut_off);
        let mut card = self.board.as_deref().filter(|_| shown)?.clone();
        if !signed {
            // Without sections, this is the way to the other face.
            card.actions.push(DialogAction {
                id: action::NOTES.into(),
                label: crate::copy::ACTION_OPEN_TALK.into(),
            });
        }
        Some(card)
    }

    /// The attempt to connect failed, or the session closed.
    pub(super) fn is_down(&self) -> bool {
        self.line.cid().is_none() && self.line.down.is_some()
    }

    pub(super) fn knows_nobody(&self) -> bool {
        self.devices.machines().next().is_none()
    }

    /// An attempt the person asked for is under way.
    pub(super) fn is_trying(&self) -> bool {
        self.board.as_ref().is_some_and(|b| b.busy)
    }
}
