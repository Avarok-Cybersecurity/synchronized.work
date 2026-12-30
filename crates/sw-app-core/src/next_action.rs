//! The buttons: an id, a label, and what the App does when one is pressed.

use crate::copy;

/// What the screen's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextAction {
    /// Reopen the transport; the fold resumes from its cursor.
    Retry,
    EnterLinkCode,
    SubmitCode,
    /// Hand the member the site's address (the host opens internal links only).
    OpenSite,
    /// Look for a Task by its words.
    FindTask,
    /// The Project's shared notes.
    OpenNotes,
    SaveNote,
    /// Back to the tree.
    ClosePanel,
    /// What the member's machines write to each other.
    OpenTalk,
}

impl NextAction {
    /// The region id of its button (in the contract's id grammar).
    pub fn id(self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::EnterLinkCode => "enter-code",
            Self::SubmitCode => "submit-code",
            Self::OpenSite => "open-site",
            Self::FindTask => "find-task",
            Self::OpenNotes => "open-notes",
            Self::SaveNote => "save-note",
            Self::ClosePanel => "close-panel",
            Self::OpenTalk => "open-talk",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [
            Self::Retry,
            Self::EnterLinkCode,
            Self::SubmitCode,
            Self::OpenSite,
            Self::FindTask,
            Self::OpenNotes,
            Self::SaveNote,
            Self::ClosePanel,
            Self::OpenTalk,
        ]
        .into_iter()
        .find(|a| a.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Retry => copy::ACTION_RETRY,
            Self::EnterLinkCode => copy::ACTION_ENTER_CODE,
            Self::SubmitCode => copy::ACTION_SUBMIT_CODE,
            Self::OpenSite => copy::ACTION_OPEN_SITE,
            Self::FindTask => copy::ACTION_FIND_TASK,
            Self::OpenNotes => copy::ACTION_OPEN_NOTES,
            Self::SaveNote => copy::ACTION_SAVE_NOTE,
            Self::ClosePanel => copy::ACTION_CLOSE_PANEL,
            Self::OpenTalk => copy::ACTION_OPEN_TALK,
        }
    }
}
