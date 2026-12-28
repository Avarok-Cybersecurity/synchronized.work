//! Making this app one of the person's Devices: an address and three words, a one-time code, and
//! the issuer's answer checked as every Device checks it. No password is ever typed here.

use citadel_identity::canonical_domain;
use sw_client::sign_in::{SignInClient, sign_in_link};
use sw_device::naming::device_label;
use sw_device::pin::IssuerPin;
use sw_device::sign_in::{PendingSignIn, accept, complete_request, refusal_reason};
use sw_protocol::gate::SignedInFor;

use super::held::{Held, Keys};
use super::ports::{Drawn, Now, System};
use super::{Call, SignInConfig};

const WHAT: SignedInFor = SignedInFor::App;

/// One attempt. Its keys are kept only once the issuer has vouched for them.
#[derive(Debug)]
pub struct Linking {
    keys: Keys,
    pending: PendingSignIn,
    pub url: String,
    pub words: [&'static str; 3],
    pub error: Option<String>,
    /// The code entered, while the issuer is asked.
    code: Option<String>,
}

/// What became of the issuer's answer.
#[derive(Debug)]
pub enum Outcome {
    Ask(Call),
    /// The person can act on what `error` says.
    Said,
    /// The address is spent: begin again, and say why.
    Again(String),
    SignedIn(Box<Held>),
}

impl Linking {
    pub fn begin(config: &SignInConfig, system: &mut dyn System) -> Result<Self, String> {
        let mut drawn = Drawn::draw(system)?;
        let keys = Keys::generate(&mut drawn);
        let pending = PendingSignIn::new(WHAT, drawn.array());
        let client = SignInClient {
            issuer: &config.issuer,
            client: WHAT.audience(),
            return_url: &config.return_url,
        };
        let state: [u8; 16] = drawn.array();
        let url =
            sign_in_link(&client, pending.verifier(), &state).map_err(|e| format!("{e:?}"))?;
        let words = pending.match_words();
        Ok(Self {
            keys,
            pending,
            url,
            words,
            error: None,
            code: None,
        })
    }

    pub fn busy(&self) -> bool {
        self.code.is_some()
    }

    fn device(&self, config: &SignInConfig) -> String {
        device_label(&config.device_name, self.keys.sign.public_key())
    }

    fn say(&mut self, error: impl Into<String>) -> Outcome {
        self.code = None;
        self.error = Some(error.into());
        Outcome::Said
    }

    /// The person entered `code`: the issuer's key first, then the code.
    pub fn enter(&mut self, code: &str, config: &SignInConfig) -> Outcome {
        if self.busy() {
            return Outcome::Said;
        }
        self.error = None;
        match complete_request(&self.pending, code, &self.device(config)) {
            Err(e) => self.say(e.to_string()),
            Ok(_) => {
                self.code = Some(code.to_owned());
                Outcome::Ask(Call::WellKnown)
            }
        }
    }

    /// `/.well-known/citadel`, held against the key pinned before, if one was.
    pub fn issuer(
        &mut self,
        answer: Result<(u16, Vec<u8>), String>,
        config: &SignInConfig,
        pin: &mut Option<IssuerPin>,
    ) -> Outcome {
        let Some(code) = self.code.clone() else {
            return Outcome::Said;
        };
        let body = match answer {
            Ok((200, body)) => body,
            Ok((status, _)) => return self.unreachable(&config.issuer, &status.to_string()),
            Err(why) => return self.unreachable(&config.issuer, &why),
        };
        let taken = canonical_domain(&config.issuer)
            .map_err(|e| e.to_string())
            .and_then(|d| IssuerPin::take(&body, &d, pin.as_ref()).map_err(|e| e.to_string()));
        match taken {
            Err(why) => self.say(format!(
                "{} did not prove who it is ({why}). Nothing was sent to it.",
                config.issuer
            )),
            Ok(taken) => {
                *pin = Some(taken);
                let request = complete_request(&self.pending, &code, &self.device(config));
                let json = request
                    .map_err(|e| e.to_string())
                    .and_then(|r| serde_json::to_vec(&r).map_err(|e| e.to_string()));
                match json {
                    Ok(json) => Outcome::Ask(Call::Complete(json)),
                    Err(why) => self.say(why),
                }
            }
        }
    }

    fn unreachable(&mut self, issuer: &str, why: &str) -> Outcome {
        self.say(format!(
            "No answer from {issuer} ({why}). Try the code again."
        ))
    }

    pub fn completed(
        mut self: Box<Self>,
        answer: Result<(u16, Vec<u8>), String>,
        config: &SignInConfig,
        pin: Option<&IssuerPin>,
        now: Now,
    ) -> (Outcome, Option<Box<Self>>) {
        let body = match answer {
            Ok((200, body)) => body,
            Ok((status, body)) => {
                let outcome = self.refused(&config.issuer, status, &refusal_reason(&body));
                return (outcome, Some(self));
            }
            Err(why) => return (self.unreachable(&config.issuer, &why), Some(self)),
        };
        let Some(pin) = pin else {
            return (self.say("Try the code again."), Some(self));
        };
        let device = self.device(config);
        let accepted = accept(
            &self.pending,
            &body,
            &config.issuer,
            &pin.key,
            &device,
            now.ms / 1000,
        );
        let accepted = match accepted {
            Ok(a) => a,
            Err(e) => {
                let why = format!("{}’s answer was not for this app ({e:?}).", config.issuer);
                return (self.say(why), Some(self));
            }
        };
        let issuer = pin.key.as_bytes().to_vec();
        match Held::new(self.keys, issuer, accepted.blob, now.ms, None) {
            Ok(held) => (Outcome::SignedIn(Box::new(held)), None),
            Err(why) => (Outcome::Again(why.into()), None),
        }
    }

    fn refused(&mut self, issuer: &str, status: u16, reason: &str) -> Outcome {
        match reason {
            "unknown_code" => self.say("That code is not known. Compare it with the page."),
            "verifier_mismatch" | "audience_mismatch" => {
                self.say("That code belongs to another address. Use the one the page showed for the address below.")
            }
            "code_expired" => Outcome::Again("That code has expired. Open this new address.".into()),
            "code_used" => Outcome::Again("That code was already used. Open this new address.".into()),
            _ => self.say(format!("{issuer} did not take the code ({status} {reason}).")),
        }
    }
}
