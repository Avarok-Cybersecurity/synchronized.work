//! What to do about a code that did not work: ask for it again, or begin with a fresh link.

use super::SignInError;

/// Codes refused for one link before it is given up, as the issuer burns a code (contract §1).
pub const TRIES_PER_LINK: u32 = 5;
/// Links one `sign-in` prints before it stops.
pub const LINKS: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// The link still stands: say this and ask again.
    AskAgain(String),
    /// This link's code is spent: say this and print another link.
    NewLink(String),
    /// Nothing the person types can help.
    Stop,
}

/// Decides from what [`super::complete_here`] answered.
pub fn after_refusal(e: &SignInError) -> Next {
    match e {
        SignInError::Code(why) => Next::AskAgain(why.to_string()),
        SignInError::Transport(why) => Next::AskAgain(format!(
            "No answer from the sign-in server ({why}). Type the code again to retry."
        )),
        SignInError::Refused { status, reason } => match reason.as_str() {
            "unknown_code" => Next::AskAgain(
                "The sign-in server does not know that code. Compare it with the page.".into(),
            ),
            "verifier_mismatch" | "audience_mismatch" => Next::AskAgain(
                "That code belongs to another link. Use the one the page showed for the link above."
                    .into(),
            ),
            "code_expired" => {
                Next::NewLink("That code has expired. Here is a fresh link.".into())
            }
            "code_used" => {
                Next::NewLink("That code was already used. Here is a fresh link.".into())
            }
            _ if *status == 429 || *status >= 500 => Next::AskAgain(format!(
                "The sign-in server cannot answer right now ({status} {reason}). Type the code again to retry."
            )),
            _ => Next::Stop,
        },
        SignInError::WellKnown(_)
        | SignInError::Accept(_)
        | SignInError::Store(_)
        | SignInError::NotSignedIn(_) => Next::Stop,
    }
}
