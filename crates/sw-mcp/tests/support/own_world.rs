//! One person's own devices around a production daemon, which is the machine `e2e` of the
//! Person 0xB2: another machine, `dgx`, and the app, `phone`.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::Value;
use sw_mcp::ipc::Request;
use sw_model::space::own_space;
use sw_protocol::gate::SignedInFor;
use sw_protocol::pad::{Place, open_text};
use sw_protocol::payload::{PadAck, PadSealed, PadText, Payload};

use super::dishonest::{Victim, id_of, receipt_saying};
use super::pad_sender::{Alice, bound_note, device_for};
use super::pad_world::{ask, home_for, issuer, person};

pub const DGX: u64 = 71;
pub const PHONE: u64 = 72;

pub struct Own {
    pub v: Victim,
    pub dgx: Alice,
    pub phone: Alice,
    pub space: String,
}

impl Own {
    pub async fn start(tag: &str) -> Self {
        let (identity, id) = person(0xB2);
        let home = home_for(tag, &identity).await;
        let of = |what, name, seed, cid| device_for(&issuer(), (what, name), 0xB2, seed, cid);
        let space = own_space(&id);
        Self {
            v: Victim::start(home, id).await,
            dgx: of(SignedInFor::Machine, "dgx", 0x71, DGX),
            phone: of(SignedInFor::App, "phone", 0x72, PHONE),
            space,
        }
    }

    /// The node lists the other machine and, if `app`, the app.
    pub async fn listed(&self, app: bool) {
        self.v.tell(self.directory(app));
        self.v.devices(if app { 3 } else { 2 }).await;
    }

    pub fn directory(&self, app: bool) -> Vec<u8> {
        let mut others = vec![&self.dgx];
        others.extend(app.then_some(&self.phone));
        self.v.directory(&self.space, &others)
    }

    /// A note `by` writes to this machine; the event it wakes with.
    pub async fn told(&self, by: &Alice, nonce: u8) -> Value {
        let note = bound_note(&self.space, by, self.v.cid, &self.v.ek, nonce);
        let id = data_encoding::HEXLOWER.encode(&id_of(&note));
        self.v.tell(note);
        self.woken(|v| v["note_id"] == serde_json::json!(id)).await
    }

    pub async fn woken(&self, want: impl Fn(&Value) -> bool) -> Value {
        let mut after = 0;
        loop {
            let wait = Request::PadWait {
                after,
                max_wait_s: 20,
                agent: None,
            };
            let v = ask(&self.v.home, wait, 25).await.unwrap();
            assert!(v["timeout"].is_null(), "no such event");
            if want(&v) {
                return v;
            }
            after = v["cursor"].as_u64().unwrap();
        }
    }

    pub async fn inbox(&self) -> Value {
        let ask_for = Request::PadInbox { project: None };
        ask(&self.v.home, ask_for, 5).await.unwrap()
    }

    /// `request` asked by the agent `name`.
    pub async fn as_agent(&self, name: &str, request: Request) -> Result<Value, String> {
        let request = Request::As {
            name: name.to_owned(),
            request: Box::new(request),
        };
        ask(&self.v.home, request, 10).await
    }

    /// The next event after `after` for the agent `name`, or for nobody by name.
    pub async fn next(&self, name: Option<&str>, after: u64, secs: u64) -> Value {
        let wait = Request::PadWait {
            after,
            max_wait_s: secs,
            agent: None,
        };
        match name {
            Some(n) => self.as_agent(n, wait).await.unwrap(),
            None => ask(&self.v.home, wait, secs + 5).await.unwrap(),
        }
    }

    /// Posts to one's own devices as `name` while the node lists them, the app too if `app`.
    pub async fn post(&self, name: Option<&str>, to: &[&str], app: bool) -> Result<Value, String> {
        let post = Request::PadPost {
            project: None,
            to: Some(to.iter().map(|t| (*t).to_owned()).collect()),
            body: "look at PR 9".into(),
            refs: vec!["PR 9".into()],
        };
        let post = match name {
            Some(n) => Request::As {
                name: n.to_owned(),
                request: Box::new(post),
            },
            None => post,
        };
        let home = self.v.home.clone();
        let asked = tokio::spawn(async move { ask(&home, post, 30).await });
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        self.v.tell(self.directory(app));
        asked.await.unwrap()
    }

    /// The ack the daemon sends next, and its bytes; the node answers `refused`.
    pub async fn acks(&mut self, refused: Option<&str>) -> (PadAck, Vec<u8>) {
        let bytes = self.v.sent_bytes(19).await;
        self.v.tell(receipt_saying(&bytes, refused));
        match super::device::signed(&bytes).1.payload {
            Payload::PadAck(a) => (a, bytes),
            other => panic!("{other:?}"),
        }
    }

    /// `sealed` as `reader` opens it, written here about `about`.
    pub fn read(&self, reader: &Alice, sealed: &PadSealed, about: Option<&[u8; 32]>) -> PadText {
        let keys = sw_mcp::store::load_keys(&self.v.home).unwrap();
        let place = Place {
            project: &self.space,
            writer: &sw_crypto::kid_of(keys.sign.public_key()),
            about,
        };
        let text = open_text(sealed, reader.cid, &reader.kem).unwrap();
        text.unbound(place).unwrap()
    }
}

pub fn keys(sealed: &PadSealed) -> Vec<u64> {
    sealed.keys.iter().map(|k| k.cid).collect()
}
