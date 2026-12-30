//! Making this app one of the person's Devices: an address and three words, a one-time code, and
//! the issuer's answer checked as every Device checks it. No password is ever typed here. The
//! code goes to the issuer through this app's own service: the challenge names this app's key,
//! so the answer is for that key or it is refused, whoever carried it.

use sw_client::sign_in::{SignInClient, challenge_link};
use sw_device::naming::device_label;
use sw_device::sign_in::{AcceptError, PendingSignIn, accept, complete_request, refusal_reason};
use sw_protocol::gate::SignedInFor;

use super::held::{Held, Keys};
use super::ports::{Drawn, Now, System};
use super::{Answered, SignInConfig};

const WHAT: SignedInFor = SignedInFor::App;

/// One attempt. Its keys are kept only once the issuer has vouched for them.
#[derive(Debug)]
pub struct Linking {
    keys: Keys,
    device: String,
    pending: PendingSignIn,
    pub url: String,
    pub words: [&'static str; 3],
    pub error: Option<String>,
    /// A code was entered, and the issuer is asked.
    pub busy: bool,
}

/// What became of a code.
#[derive(Debug)]
pub enum Outcome {
    /// `POST /sign-in/complete` with this.
    Ask(Vec<u8>),
    /// The person can act on what `error` says.
    Said,
    /// The address is spent: begin again, and say why.
    Again(String),
    SignedIn(Box<Held>),
}

/// The words of a failure for the host's log: the person is told what to do instead.
pub fn log_line(answer: &Answered) -> Option<String> {
    match answer {
        Ok((200, _)) => None,
        Ok((status, body)) => Some(format!("sign-in: {status} {}", refusal_reason(body))),
        Err(why) => Some(format!("sign-in: {why}")),
    }
}

impl Linking {
    pub fn begin(config: &SignInConfig, system: &mut dyn System) -> Result<Self, String> {
        let mut drawn = Drawn::draw(system)?;
        let keys = Keys::generate(&mut drawn);
        let device = device_label(&config.device_name, keys.sign.public_key());
        let pending = PendingSignIn::naming(WHAT, drawn.array(), &device)
            .ok_or("this app's name is too long to sign in with")?;
        let client = SignInClient {
            issuer: &config.issuer,
            client: WHAT.audience(),
            return_url: &config.return_url,
        };
        let state: [u8; 16] = drawn.array();
        let url =
            challenge_link(&client, &pending.challenge, &state).map_err(|e| format!("{e:?}"))?;
        let words = pending.match_words();
        Ok(Self {
            keys,
            device,
            pending,
            url,
            words,
            error: None,
            busy: false,
        })
    }

    fn say(&mut self, error: impl Into<String>) -> Outcome {
        self.busy = false;
        self.error = Some(error.into());
        Outcome::Said
    }

    /// The person entered `code`.
    pub fn enter(&mut self, code: &str) -> Outcome {
        if self.busy {
            return Outcome::Said;
        }
        self.error = None;
        let request = complete_request(&self.pending, code, &self.device);
        let json = request
            .map_err(|e| e.to_string())
            .and_then(|r| serde_json::to_vec(&r).map_err(|e| e.to_string()));
        match json {
            Ok(json) => {
                self.busy = true;
                Outcome::Ask(json)
            }
            Err(why) => self.say(why),
        }
    }

    pub fn completed(
        mut self: Box<Self>,
        answer: Answered,
        config: &SignInConfig,
        now: Now,
    ) -> (Outcome, Option<Box<Self>>) {
        let body = match answer {
            Ok((200, body)) => body,
            Ok((status, body)) => {
                let outcome = self.refused(config, status, &refusal_reason(&body));
                return (outcome, Some(self));
            }
            Err(_) => {
                let why = format!(
                    "{} did not answer. Check that this computer is online, then try the code again.",
                    config.through
                );
                return (self.say(why), Some(self));
            }
        };
        let accepted = accept(
            &self.pending,
            &body,
            &config.issuer,
            &config.issuer_key,
            &self.device,
            now.ms / 1000,
        );
        let accepted = match accepted {
            Ok(a) => a,
            Err(e) => return (self.say(not_accepted(&e, &config.issuer)), Some(self)),
        };
        let issuer = config.issuer_key.as_bytes().to_vec();
        match Held::new(self.keys, issuer, accepted.blob, now.ms, None) {
            Ok(held) => (Outcome::SignedIn(Box::new(held)), None),
            Err(why) => (Outcome::Again(why.into()), None),
        }
    }

    fn refused(&mut self, config: &SignInConfig, status: u16, reason: &str) -> Outcome {
        let SignInConfig {
            issuer, through, ..
        } = config;
        match (reason, status) {
            ("unknown_code", _) => self.say("That code is not known. Compare it with the page."),
            ("verifier_mismatch" | "audience_mismatch", _) => {
                self.say("That code belongs to another address. Use the one the page showed for the address below.")
            }
            ("code_expired", _) => {
                Outcome::Again("That code has expired. Open this new address.".into())
            }
            ("code_used", _) => {
                Outcome::Again("That code was already used. Open this new address.".into())
            }
            ("issuer_no_answer", _) => self.say(format!(
                "{issuer} did not answer {through}. Wait a minute, then try the code again."
            )),
            (_, 429) => self.say("Too many tries. Wait a minute, then try the code again."),
            // A service or an issuer that does not know this way of signing in.
            ("malformed_request", _) | (_, 404 | 405) => self.say(format!(
                "{through} cannot sign in this version of the app. Update the app if you are offered to, or try again later."
            )),
            _ => self.say(format!(
                "{through} could not check the code now. Wait a minute, then try it again."
            )),
        }
    }
}

/// An answer that is not the issuer's word for this app's key, and what to do about it.
fn not_accepted(e: &AcceptError, issuer: &str) -> String {
    use citadel_identity::AssertionError::{Expired, Signature};
    match e {
        AcceptError::Assertion(Signature(_)) => format!(
            "The answer is not signed with the key of {issuer} this version of the app knows. Update the app, then sign in again."
        ),
        AcceptError::Assertion(Expired { .. }) => {
            "The answer has already expired. Check this computer’s clock, then choose Start again."
                .into()
        }
        _ => "The answer was not for this app, so nothing was kept. Choose Start again.".into(),
    }
}
