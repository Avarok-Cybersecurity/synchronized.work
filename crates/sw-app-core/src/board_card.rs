//! Every state of the project's board but the tree itself, as a card of the page's: what
//! happened in one sentence, then what follows, one main action and quieter ones.

use citadel_app_sdk_types::calls::DialogAction;
use citadel_app_sdk_types::calls::conversation::{ConversationCard, ConversationField};

use crate::copy;
use crate::next_action::NextAction;
use crate::screen::{AppError, EmptyReason, LinkScreen, Screen};
use crate::talk::action;

/// Longer than a code, so that a pasted one with spaces fits.
const CODE_CHARS: u32 = 32;

fn button(a: &NextAction) -> DialogAction {
    DialogAction {
        id: a.id().into(),
        label: a.label().into(),
    }
}

fn card(heading: &str, lines: Vec<String>, actions: &[NextAction]) -> ConversationCard {
    ConversationCard {
        heading: heading.into(),
        lines,
        copy: None,
        words: Vec::new(),
        field: None,
        error: None,
        busy: false,
        actions: actions.iter().map(button).collect(),
        guide: None,
    }
}

fn own(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

fn failed(e: &AppError, asked: bool) -> ConversationCard {
    let follows = match (asked, e.may_pass()) {
        (true, _) => vec![copy::AGAIN_NOW.to_owned()],
        (false, true) => {
            let mut said = vec![copy::AGAIN_BY_ITSELF.to_owned()];
            said.extend(e.advice().into_iter().filter(|l| !copy::is_retry(l)));
            said
        }
        (false, false) => e.advice(),
    };
    let lines = vec![e.what_happened(), follows.join(" ")];
    let mut c = card(e.title(), lines, &e.actions());
    c.busy = asked;
    c
}

fn link(l: &LinkScreen, screen: &Screen) -> ConversationCard {
    let mut c = card(copy::LINK_CARD_TITLE, own(copy::LINK_CARD_BODY), &[]);
    c.field = Some(ConversationField {
        label: copy::LINK_FIELD_LABEL.into(),
        hint: copy::LINK_CARD_HINT.into(),
        max_chars: CODE_CHARS,
    });
    c.busy = l.pending.is_some();
    c.lines
        .extend(c.busy.then(|| copy::LINK_PENDING.to_owned()));
    let actions = match c.busy {
        true => vec![NextAction::SubmitCode, NextAction::OpenSite],
        false => screen.actions(),
    };
    c.actions = actions.iter().map(button).collect();
    c.error = match (&l.refused, l.incomplete) {
        (_, true) => Some(copy::LINK_INCOMPLETE.into()),
        (Some(_), false) => Some(copy::LINK_REFUSED.into()),
        (None, false) => None,
    };
    c
}

/// `None` for the tree, which is the canvas's. `last` is what failed before the attempt under
/// way, and `asked` whether the person asked for that one.
pub fn of(screen: &Screen, last: Option<&AppError>, asked: bool) -> Option<ConversationCard> {
    Some(match (screen, last) {
        (Screen::Live, _) => return None,
        (Screen::Error(e), _) => failed(e, false),
        (Screen::Connecting, Some(e)) => failed(e, asked),
        (Screen::Connecting, None) => {
            let mut c = card(copy::CONNECTING_TITLE, own(copy::CONNECTING_BODY), &[]);
            c.busy = true;
            c
        }
        (Screen::NeedsLink(l), _) => link(l, screen),
        (Screen::Empty(EmptyReason::NoProject), _) => card(
            copy::EMPTY_NO_PROJECT_TITLE,
            vec![copy::EMPTY_NO_PROJECT_BODY.join(" ")],
            &screen.actions(),
        ),
        (Screen::Empty(EmptyReason::NothingYet), _) => card(
            copy::EMPTY_NOTHING_TITLE,
            vec![copy::EMPTY_NOTHING_BODY.join(" ")],
            &screen.actions(),
        ),
        (Screen::Empty(EmptyReason::SignedIn), _) => {
            let body = own(copy::EMPTY_SIGNED_IN_CARD);
            let mut c = card(copy::EMPTY_SIGNED_IN_TITLE, body, &[]);
            c.actions.push(DialogAction {
                id: action::SIGN_OUT.into(),
                label: copy::ACTION_SIGN_OUT.into(),
            });
            c
        }
    })
}
