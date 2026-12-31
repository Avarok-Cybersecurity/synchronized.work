//! Everything the conversation says that is not a note: the cards before it and what stands
//! around it.

use citadel_app_sdk_types::calls::DialogAction;
use citadel_app_sdk_types::calls::conversation::{
    CONVERSATION_MAX_ENTRIES, CONVERSATION_MAX_LINE_CHARS, ConversationAside, ConversationCard,
    ConversationComposer, ConversationCopy, ConversationField, ConversationLine, ConversationParty,
    ConversationView,
};

use super::devices::{Device, Devices};
use super::linking::Linking;
use super::words;

/// Longer than any code, so that a pasted one with spaces fits.
const CODE_CHARS: u32 = 64;
/// Whose this is, beside what the page says of it.
pub const AUDIENCE: &str = "This shows your own machines and bots. Others who open this tab see theirs. A project's notes are seen by its members.";
const KEYS_LINE: &str = "The app keeps its keys on this computer. Whoever controls this computer account can read them. Signing the app out deletes them.";

/// The actions of the cards and the view, by id.
pub mod action {
    pub const SIGN_IN: &str = "sign_in";
    pub const ENTER: &str = "enter";
    pub const BOARD: &str = "board";
    pub const SIGN_OUT: &str = "sign_out";
    pub const SIGN_OUT_NOW: &str = "sign_out_now";
    pub const STAY: &str = "stay";
    pub const RETRY: &str = "retry";
    /// The sections of a dressed conversation.
    pub const NOTES: &str = "notes";
    pub const BOTS: &str = "bots";
    pub const SETUP: &str = "setup";
}

pub(super) fn act(id: &str, label: &str) -> DialogAction {
    DialogAction {
        id: id.into(),
        label: label.into(),
    }
}

/// At most as long as the page takes for a line.
pub fn line(text: &str) -> String {
    text.chars().take(CONVERSATION_MAX_LINE_CHARS).collect()
}

fn card(heading: &str, lines: &[&str], actions: Vec<DialogAction>) -> ConversationCard {
    ConversationCard {
        heading: heading.into(),
        lines: lines.iter().map(|l| line(l)).collect(),
        copy: None,
        words: Vec::new(),
        field: None,
        error: None,
        busy: false,
        actions,
        guide: None,
    }
}

pub fn loading() -> ConversationCard {
    let mut c = card(
        "Opening",
        &["Reading what this app kept on this computer."],
        Vec::new(),
    );
    c.busy = true;
    c
}

/// Why this app has no keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Without {
    NeverSignedIn,
    /// The person signed it out here.
    SignedOut,
    /// One of their machines did.
    SignedOutBy(String),
}

pub fn sign_in(why: &Without, error: Option<&str>) -> ConversationCard {
    let board = act(action::BOARD, "Project board");
    let deleted = "Its keys and the notes it kept on this computer are deleted.";
    let again = vec![act(action::SIGN_IN, "Sign in again"), board.clone()];
    let mut c = match why {
        Without::NeverSignedIn => card(
            "See your machines talk",
            &[
                "This app becomes one of your devices on synchronized.work, so your machines can send it copies of their notes.",
                KEYS_LINE,
                "Where you add it more than once, for a page and for yourself, each is a device of its own with its own notes.",
            ],
            vec![act(action::SIGN_IN, "Sign in"), board],
        ),
        Without::SignedOut => card("This app is signed out", &[deleted, KEYS_LINE], again),
        Without::SignedOutBy(name) => card(
            "This app was signed out",
            &[&format!("{name} signed it out."), deleted, KEYS_LINE],
            again,
        ),
    };
    c.error = error.map(line);
    c
}

pub fn code(l: &Linking) -> ConversationCard {
    let mut c = card(
        "Approve this app",
        &[
            "1. Open this address in a browser where you are signed in to Citadel.",
            "2. Check that the page shows the same three words.",
            "3. Type the code it gives you.",
        ],
        vec![
            act(action::ENTER, "Continue"),
            act(action::SIGN_IN, "Start again"),
        ],
    );
    c.copy = Some(ConversationCopy {
        label: "Copy the address".into(),
        text: l.url.clone(),
    });
    c.words = l.words.iter().map(|w| (*w).to_owned()).collect();
    c.field = Some(ConversationField {
        label: "Code from that page".into(),
        hint: "It works once and for ten minutes.".into(),
        max_chars: CODE_CHARS,
    });
    c.error = l.error.as_deref().map(line);
    c.busy = l.busy;
    c
}

pub fn unreadable(why: &str) -> ConversationCard {
    let lines = ["This app could not read what it kept on this computer."];
    let actions = vec![
        act(action::RETRY, "Try again"),
        act(action::BOARD, "Project board"),
    ];
    let mut c = card("Not opened", &lines, actions);
    c.error = Some(line(why));
    c
}

pub fn undeleted(why: &str) -> ConversationCard {
    let lines = ["This app is signed out, but its keys are still on this computer."];
    let actions = vec![act(action::SIGN_OUT_NOW, "Delete them again")];
    let mut c = card("Not deleted", &lines, actions);
    c.error = Some(line(why));
    c
}

/// Before signing out: what it does, and what it cannot do.
pub fn leaving(name: &str, notes: usize) -> ConversationCard {
    let notes = match notes {
        1 => "the 1 note".to_owned(),
        n => format!("the {n} notes"),
    };
    card(
        "Sign this app out?",
        &[
            &format!(
                "This deletes its keys and {notes} it kept on this computer. Your machines keep theirs."
            ),
            &format!(
                "They list this app until you run “sw-mcp device sign-out {name}” on one of them."
            ),
        ],
        vec![
            act(action::SIGN_OUT_NOW, "Sign out"),
            act(action::STAY, "Keep it signed in"),
        ],
    )
}

/// What is known beside the rows.
pub struct Around<'a> {
    pub devices: &'a Devices,
    pub since_ms: u64,
    /// What to say where no machine is shown.
    pub nobody: &'static str,
    pub notice: Option<ConversationLine>,
    /// Whether the person can ask for the session again.
    pub reconnect: bool,
    pub composer: ConversationComposer,
    pub asides: Vec<ConversationAside>,
}

pub fn view(a: Around<'_>) -> ConversationView {
    let parties: Vec<ConversationParty> = a
        .devices
        .machines()
        .take(CONVERSATION_MAX_ENTRIES)
        .map(|(kid, d)| party(kid, d, a.devices))
        .collect();
    let empty = if parties.is_empty() {
        a.nobody.into()
    } else {
        words::when(
            "Earlier notes cannot be read here. No notes since",
            a.since_ms,
        )
    };
    let actions = [
        (action::RETRY, "Connect again", a.reconnect),
        (action::BOARD, "Project board", true),
        (action::SIGN_OUT, "Sign this app out", true),
    ];
    let actions = actions.iter().filter(|(_, _, offered)| *offered);
    let actions = actions.map(|(id, label, _)| act(id, label)).collect();
    ConversationView {
        notice: a.notice,
        audience: AUDIENCE.into(),
        empty,
        parties,
        everyone: "Every machine".into(),
        composer: a.composer,
        asides: a.asides,
        actions,
    }
}

fn party(kid: &str, d: &Device, all: &Devices) -> ConversationParty {
    let agents: Vec<&str> = d.agents.iter().map(String::as_str).collect();
    ConversationParty {
        id: kid.to_owned(),
        name: line(&all.name(kid)),
        state: state_of(d),
        lines: (!agents.is_empty())
            .then(|| line(&agents.join(", ")))
            .into_iter()
            .collect(),
        group: Some("Your machines".into()),
        writable: d.signed_out_ms.is_none(),
        bot: None,
    }
}

pub fn state_of(d: &Device) -> ConversationLine {
    match (d.signed_out_ms, d.heard_ms) {
        (Some(at), _) => words::when("signed out", at),
        (None, Some(at)) => words::when("last heard", at),
        (None, None) => "not heard from yet".into(),
    }
}
