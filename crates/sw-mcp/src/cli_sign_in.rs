//! `sw-mcp sign-in`: the link, the words and the code, in a terminal that may be in tmux on a
//! machine with no screen. The verifier lives in this process until the code comes back, so the
//! person may take as long as they like, detach and come back.

use citadel_identity::fingerprint;

use crate::adapters::OsEntropy;
use crate::config::Config;
use crate::home::Home;
use crate::signin::{
    LINKS, Next, PendingSignIn, SignInError, SignInLink, SignedIn, TRIES_PER_LINK, after_refusal,
};
use crate::terminal::{Stdio, Terminal, hyperlink};

/// The half of a sign-in that needs the network and the machine.
pub trait Attempts {
    fn start(&mut self) -> (PendingSignIn, SignInLink);
    fn complete(
        &mut self,
        pending: &PendingSignIn,
        code: &str,
    ) -> impl Future<Output = Result<SignedIn, SignInError>>;
}

/// A new link per attempt, and the pinned issuer.
#[derive(Debug)]
pub struct Issuer<'a> {
    pub home: &'a Home,
    pub config: &'a Config,
}

impl Attempts for Issuer<'_> {
    fn start(&mut self) -> (PendingSignIn, SignInLink) {
        let c = self.config;
        crate::signin::start(OsEntropy.array(), &c.sign_in_issuer, &c.device_slug)
    }
    async fn complete(
        &mut self,
        pending: &PendingSignIn,
        code: &str,
    ) -> Result<SignedIn, SignInError> {
        crate::signin::complete_here(self.home, self.config, pending, code).await
    }
}

fn show(t: &mut impl Terminal, link: &SignInLink) {
    let url = if t.interactive() {
        hyperlink(&link.url)
    } else {
        link.url.clone()
    };
    t.say("");
    t.say("1. Open this link on the computer that holds your Citadel identity:");
    t.say("");
    // At the left edge on a line of its own, so that copying it by hand takes nothing else.
    t.say(&url);
    t.say("");
    t.say(&format!(
        "2. Check that the page shows these words:  {}",
        link.match_words.join(" ")
    ));
    t.say("3. Approve it there, and type the code it shows here.");
    t.say("");
}

/// Prints a link and reads codes until one works. A mistyped code is asked for again; a spent one
/// gets a fresh link.
pub async fn run(t: &mut impl Terminal, a: &mut impl Attempts) -> Result<SignedIn, String> {
    let mut why = None;
    for _ in 0..LINKS {
        if let Some(why) = why.take() {
            t.say(why);
        }
        let (pending, link) = a.start();
        show(t, &link);
        if t.interactive() {
            t.say("Type c to copy the link, or press Enter to see it again.");
        }
        match codes(t, a, &pending, &link).await? {
            Some(done) => return Ok(done),
            None => why = Some("Here is a fresh link; the one above no longer works."),
        }
    }
    Err("too many codes were refused; run `sw-mcp sign-in` again when you are ready".into())
}

/// Reads codes for one link; `None` when it is spent.
async fn codes(
    t: &mut impl Terminal,
    a: &mut impl Attempts,
    pending: &PendingSignIn,
    link: &SignInLink,
) -> Result<Option<SignedIn>, String> {
    let mut refused = 0;
    while refused < TRIES_PER_LINK {
        let Some(line) = t.ask("Code: ")? else {
            return Err("no code was given; run `sw-mcp sign-in` again".into());
        };
        match line.trim() {
            "" => {
                show(t, link);
                continue;
            }
            "c" | "C" if t.interactive() => {
                let said = t.copy(&link.url);
                t.say(&said);
                continue;
            }
            _ => {}
        }
        let error = match a.complete(pending, &line).await {
            Ok(done) => return Ok(Some(done)),
            Err(e) => e,
        };
        match after_refusal(&error) {
            Next::AskAgain(why) => t.say(&why),
            Next::NewLink(why) => {
                t.say(&why);
                return Ok(None);
            }
            Next::Stop => return Err(error.to_string()),
        }
        // Only what the issuer refused counts: it burns a code after as many.
        if matches!(error, SignInError::Refused { .. }) {
            refused += 1;
        }
    }
    Ok(None)
}

/// `3forj6ftckvpoy2r` as the sign-in page writes it, `3for-j6ft-ckvp-oy2r`.
pub fn grouped(id_fp: &str) -> String {
    let chars: Vec<char> = id_fp.chars().collect();
    let groups: Vec<String> = chars.chunks(4).map(|c| c.iter().collect()).collect();
    groups.join("-")
}

/// Whose account a finished sign-in is for.
pub fn account_of(done: &SignedIn) -> Result<String, String> {
    let pk = citadel_identity::MlDsa65Pk::from_bytes(&done.accepted.identity_pk)
        .map_err(|e| format!("{e:?}"))?;
    Ok(grouped(&fingerprint(&pk)))
}

pub async fn sign_in(home: Home, config: Config, json: bool) -> Result<(), String> {
    let mut t = Stdio { to_stderr: json };
    let mut issuer = Issuer {
        home: &home,
        config: &config,
    };
    let done = run(&mut t, &mut issuer).await?;
    if json {
        println!("{}", done.to_json());
        return Ok(());
    }
    t.say("");
    t.say(&format!(
        "Signed in. This machine is \"{}\" in the account {}.",
        config.device_slug,
        account_of(&done)?
    ));
    t.say(match done.daemon {
        Ok(_) => "Its daemon is running and has it. To check the rest: sw-mcp setup",
        Err(_) => "Next: sw-mcp setup    (starts it, adds it to Claude Code, lists your machines)",
    });
    Ok(())
}
