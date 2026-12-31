//! The conversation of the Citadel App against this node's real core: two machines and the app
//! of one person, the issuer played here with the testkit's key, and the page as a table of rows.
#![allow(dead_code)]

mod issuer;
pub use issuer::config;
use issuer::issuer_key;
pub mod dressed;
pub mod written;
pub use written::hex;

use std::collections::BTreeMap;

use citadel_app_sdk_types::calls::conversation::{
    ConversationCard, ConversationEvent, ConversationFace, ConversationLook, ConversationRow,
    ConversationView,
};
use citadel_identity::{MlDsa65Pk, ServerKey, SignInAssertion};
use data_encoding::BASE64URL_NOPAD;
use sw_app_core::talk::{In, Now, Out, SignInConfig, System, Talk, action};
use sw_model::space::own_space;
use sw_protocol::agent::{AgentAt, AgentName, Named};
use sw_protocol::gate::SignedInFor;
use sw_protocol::pad::{Place, seal_text};
use sw_protocol::payload::{PadAck, PadNote, PadScope, PadText, Payload, SignOut};
use sw_protocol::ports::MessageSigner as _;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;

use crate::pad_support::*;

pub const ISSUER: &str = "work.avarok.net";
pub const CODE: &str = "K7QM-2XRA";
/// Alice's machines: `dev` with account 101, and another one of that name with 105.
pub const M1: u8 = 1;
pub const M2: u8 = 5;

#[derive(Debug)]
pub struct Computer {
    pub now: Now,
    entropy: LabelledEntropy,
}

impl System for Computer {
    fn now(&mut self) -> Result<Now, String> {
        Ok(self.now)
    }
    fn random(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let mut out = vec![0; len];
        sw_crypto::Entropy::fill(&mut self.entropy, &mut out);
        Ok(out)
    }
}

pub struct TalkWorld {
    pub pad: Pad,
    pub talk: Talk,
    pub computer: Computer,
    pub kept: BTreeMap<String, Vec<u8>>,
    pub rows: BTreeMap<String, ConversationRow>,
    pub face: Option<ConversationFace>,
    pub look: Option<ConversationLook>,
    /// The page draws looks.
    pub dressed: bool,
    pub log: Vec<String>,
    pub sent: Vec<Vec<u8>>,
    pub boards: usize,
    pub on_board: Vec<Out>,
    /// What became of each send.
    pub answers: Vec<(u32, Option<String>)>,
    /// What the app sends goes nowhere.
    pub deaf: bool,
    /// What the issuer answers a code with, where that is not an assertion.
    pub refuse_code: Option<(u16, &'static str)>,
    /// What the host between the app and the issuer does to a request.
    pub on_the_way: Option<fn(&mut serde_json::Value)>,
    /// What it answers with, whatever the issuer said.
    pub instead: Option<Vec<u8>>,
    /// The issuer's last answer.
    pub answered: Vec<u8>,
    pub issuer: ServerKey,
    pub own: String,
}

impl TalkWorld {
    pub fn new() -> Self {
        let mut pad = Pad::standard();
        pad.enrol(M2);
        let own = own_space(&pad.a.id_fp());
        Self {
            pad,
            talk: Talk::new(config()),
            computer: Computer {
                now: Now { ms: NOW },
                entropy: LabelledEntropy::new("app"),
            },
            kept: BTreeMap::new(),
            rows: BTreeMap::new(),
            face: None,
            look: None,
            dressed: false,
            log: Vec::new(),
            sent: Vec::new(),
            boards: 0,
            on_board: Vec::new(),
            answers: Vec::new(),
            deaf: false,
            refuse_code: None,
            on_the_way: None,
            instead: None,
            answered: Vec::new(),
            issuer: issuer_key(),
            own,
        }
    }

    /// Signed in, enrolled and listed.
    pub fn signed_in() -> Self {
        let mut w = Self::new();
        w.start();
        w.connect();
        w.act(action::SIGN_IN, None);
        w.act(action::ENTER, Some(CODE));
        w
    }

    pub fn start(&mut self) {
        let outs = self.talk.start();
        self.perform(outs);
    }

    /// The same computer, the app opened anew.
    pub fn reopen(&mut self) {
        self.close();
        self.pad.node.disconnected(APP_CID);
        self.talk = Talk::new(config()).dressed(self.dressed);
        self.rows.clear();
        self.start();
    }

    pub fn close(&mut self) {
        let outs = self.talk.close();
        self.perform(outs);
    }

    pub fn connect(&mut self) {
        let sent = self.pad.online(APP_CID);
        self.feed(In::Online { cid: APP_CID });
        self.deliver(sent);
    }

    pub fn disconnect(&mut self) {
        self.pad.node.disconnected(APP_CID);
        self.feed(In::Offline { why: None });
    }

    pub fn act(&mut self, id: &str, text: Option<&str>) {
        self.feed(In::Did(ConversationEvent::Action {
            id: id.into(),
            text: text.map(Into::into),
        }));
    }

    pub fn tick(&mut self, ms: u64) {
        self.computer.now.ms += ms;
        self.feed(In::Tick(ms));
    }

    pub fn feed(&mut self, input: In) {
        let outs = self.talk.handle(input, &mut self.computer);
        self.perform(outs);
    }

    /// The node's messages to the app's session, as the host hands them over.
    pub fn deliver(&mut self, sent: Vec<(u64, Vec<u8>)>) {
        for (_, bytes) in sent.into_iter().filter(|(to, _)| *to == APP_CID) {
            let m = SwMessage::from_bytes(&bytes).unwrap();
            if Talk::takes(&m) {
                self.feed(In::Message(m));
            }
        }
        self.tick(16);
    }

    fn perform(&mut self, outs: Vec<Out>) {
        // What is answered comes last, as an answer never overtakes what was said with the question.
        let asks = |o: &Out| matches!(o, Out::Read(_) | Out::Complete(_) | Out::Send(_));
        let (asked, said): (Vec<Out>, Vec<Out>) = outs.into_iter().partition(asks);
        for out in said.into_iter().chain(asked) {
            match out {
                Out::Read(key) => {
                    let value = Ok(self.kept.get(key).cloned());
                    self.feed(In::Kept { key, value });
                }
                Out::Write(key, value) => {
                    self.kept.insert(key.into(), value);
                }
                Out::Forget(key) => {
                    self.kept.remove(key);
                }
                Out::Complete(json) => {
                    let answer = self.complete(&json);
                    self.feed(In::Completed(Ok(answer)));
                }
                Out::Send(bytes) => {
                    self.sent.push(bytes.clone());
                    if self.deaf {
                        continue;
                    }
                    match self.pad.raw(APP_CID, &bytes) {
                        Ok(sent) => self.deliver(sent),
                        Err(e) => self.log.push(format!("the node refused: {e:?}")),
                    }
                }
                Out::Show(face, look) => (self.face, self.look) = (Some(*face), look.map(|l| *l)),
                Out::Rows { put, gone } => {
                    assert!(put.len() <= 100 && gone.len() <= 100);
                    for id in gone {
                        self.rows.remove(&id);
                    }
                    self.rows.extend(put.into_iter().map(|r| (r.id.clone(), r)));
                }
                Out::Answer { send, refused } => self.answers.push((send, refused)),
                out @ (Out::Reconnect | Out::OnBoard { .. }) => self.on_board.push(out),
                Out::Board => self.boards += 1,
                Out::Log(why) => self.log.push(why),
            }
        }
    }

    pub fn card(&self) -> &ConversationCard {
        match self.face.as_ref().unwrap() {
            ConversationFace::Card(c) => c,
            ConversationFace::View(v) => panic!("a conversation, not a card: {v:?}"),
        }
    }

    pub fn view(&self) -> &ConversationView {
        match self.face.as_ref().unwrap() {
            ConversationFace::View(v) => v,
            ConversationFace::Card(c) => panic!("a card, not a conversation: {c:?}"),
        }
    }

    pub fn name(&self, who: u8) -> String {
        let kid = sw_crypto::kid_of(self.pad.dev(who).sign.public_key());
        format!("dev#{}", &hex(&kid)[..8])
    }
}
