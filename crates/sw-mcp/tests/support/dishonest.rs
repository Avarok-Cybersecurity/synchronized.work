//! A victim's production daemon on a node that says and hides what the test wants.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use serde_json::{Value, json};
use sw_mcp::home::{Home, write_private};
use sw_mcp::ipc::Request;
use sw_model::IdFp;
use sw_model::work::Work;
use sw_protocol::pad::{Recipient, seal_work};
use sw_protocol::payload::pad::PadSealed;
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;

use super::node::StandInNode;
use super::pad_sender::Alice;
use super::pad_world::{Running, ask, home_for, person, until};
pub use super::says::*;

pub struct Victim {
    pub node: StandInNode,
    running: Option<Running>,
    pub home: Home,
    pub id: IdFp,
    pub cid: u64,
    pub proof: Vec<u8>,
    pub ek: Vec<u8>,
}

impl Victim {
    pub async fn start(home: Home, id: IdFp) -> Self {
        let mut node = super::node::start();
        let running = Some(Running::start(&home, node.ws_port));
        let _hello = node.next(60).await;
        let proof = node.next(30).await;
        let cid = super::device::signed(&proof).1.from;
        let keys = sw_mcp::store::load_keys(&home).unwrap();
        Self {
            node,
            running,
            home,
            id,
            cid,
            proof,
            ek: keys.kem.encapsulation_key().to_vec(),
        }
    }

    pub fn stop(&mut self) {
        self.running = None;
    }

    pub fn start_again(&mut self) {
        self.running = Some(Running::start(&self.home, self.node.ws_port));
    }

    pub fn tell(&self, bytes: Vec<u8>) {
        self.node.to_device.send(bytes).unwrap();
    }

    /// The node's directory of `project`: this Device and `others`.
    pub fn directory(&self, project: &str, others: &[&Alice]) -> Vec<u8> {
        let mut members = vec![(self.id.clone(), vec![Bytes(self.proof.clone())])];
        for o in others {
            let proof = Bytes(o.proof.clone());
            match members.iter_mut().find(|(id, _)| *id == o.id) {
                Some((_, proofs)) => proofs.push(proof),
                None => members.push((o.id.clone(), vec![proof])),
            }
        }
        let members = members
            .into_iter()
            .map(|(id_fp, proofs)| PadMember {
                display: id_fp.as_str().to_owned(),
                id_fp,
                proofs,
            })
            .collect();
        SwMessage::Unsigned(Payload::PadDirectory(PadDirectory {
            project: project.into(),
            members: Some(members),
            retention_ms: Some(3_600_000),
        }))
        .to_bytes()
        .unwrap()
    }

    /// Runs `request` while the node stores every write; its answer.
    pub async fn stored(&mut self, request: Request) -> Result<Value, String> {
        self.answered(request, None).await
    }

    /// Runs `request` while the node has no room for the messages of type `full`.
    pub async fn answered(&mut self, request: Request, full: Option<u8>) -> Result<Value, String> {
        let home = self.home.clone();
        let mut asked = tokio::spawn(async move { ask(&home, request, 30).await });
        loop {
            tokio::select! {
                done = &mut asked => return done.unwrap(),
                sent = self.node.next(40) => {
                    let Ok(SwMessage::Signed { typ, .. }) = SwMessage::from_bytes(&sent) else {
                        continue;
                    };
                    let stored = full != Some(typ);
                    if stored && typ == 27 {
                        self.tell(sent.clone());
                    }
                    self.tell(receipt(&sent, stored));
                }
            }
        }
    }

    /// Posts to everybody in `project`, the node answering with `directory`. The Devices the
    /// note was sealed to, or why there is none.
    pub async fn post(&mut self, project: &str, directory: Vec<u8>) -> Result<Vec<u64>, String> {
        self.post_to(project, None, directory).await
    }

    pub async fn post_to(
        &mut self,
        project: &str,
        to: Option<Vec<String>>,
        directory: Vec<u8>,
    ) -> Result<Vec<u64>, String> {
        let post = Request::PadPost {
            project: Some(project.into()),
            to,
            body: "secret".into(),
            refs: vec![],
        };
        // What it learned until now made it ask on its own account: that is not this question.
        while tokio::time::timeout(Duration::from_millis(700), self.node.from_device.recv())
            .await
            .is_ok()
        {}
        let home = self.home.clone();
        let asked = tokio::spawn(async move { ask(&home, post, 30).await });
        self.unsigned(21).await;
        self.tell(directory);
        asked.await.unwrap()?;
        let Payload::PadNote(n) = self.sent(18).await else {
            unreachable!()
        };
        Ok(n.body.keys.iter().map(|k| k.cid).collect())
    }

    /// Asks for the join requests and is shown `requests`.
    pub async fn asks_and_is_shown(&mut self, r: Request, requests: Vec<PendingJoin>) -> Value {
        let home = self.home.clone();
        let asked = tokio::spawn(async move { ask(&home, r, 30).await });
        self.unsigned(24).await;
        self.tell(join_pending(requests));
        asked.await.unwrap().unwrap()
    }

    /// Waits for an unsigned message of `typ`.
    async fn unsigned(&mut self, typ: u8) {
        loop {
            let sent = self.node.next(20).await;
            if matches!(SwMessage::from_bytes(&sent), Ok(SwMessage::Unsigned(p)) if p.typ() == typ)
            {
                return;
            }
        }
    }

    /// The next message of `typ` the daemon sends.
    pub async fn sent(&mut self, typ: u8) -> Payload {
        super::device::signed(&self.sent_bytes(typ).await).1.payload
    }

    /// The same, as it was sent.
    pub async fn sent_bytes(&mut self, typ: u8) -> Vec<u8> {
        loop {
            let bytes = self.node.next(40).await;
            let sent = SwMessage::from_bytes(&bytes);
            if matches!(sent, Ok(SwMessage::Signed { typ: t, .. }) if t == typ) {
                return bytes;
            }
        }
    }

    /// Work on `repos`, sealed to this Device as if by `from` in `p`.
    pub fn board_from(&self, from: u64, repos: &[&str]) -> PadSealed {
        let item = |repo: &&str| {
            let work = Work {
                agent: format!("on {repo}"),
                repo: (*repo).to_owned(),
                branch: None,
                files: vec!["src/lib.rs".into()],
                summary: "s".into(),
            };
            WorkItem::new(work, 1)
        };
        let text = WorkText {
            agents: repos.iter().map(item).collect(),
        };
        let to = Recipient {
            cid: self.cid,
            seal_pk: &self.ek,
        };
        seal_work(&text, ("p", from), &[to], &mut LabelledEntropy::new("b")).unwrap()
    }

    pub fn board(&self, by: &Alice, body: PadSealed) -> Vec<u8> {
        let board = WorkBoard {
            project: "p".into(),
            body,
            proof: Bytes(by.proof.clone()),
        };
        by.signed(Payload::WorkBoard(board), 80)
    }

    pub async fn devices(&self, n: usize) -> Value {
        let listed = move |v: &Value| v["devices"].as_array().is_some_and(|d| d.len() == n);
        until(&self.home, 20, Request::Devices, listed).await
    }
}

/// Bob, invited to `p` by Alice (0xA1), sharing one repository there.
pub async fn bob(tag: &str) -> Victim {
    let (identity, id) = person(0xB2);
    let home = home_for(tag, &identity).await;
    let known = json!({ "projects": { "p": { "name": "Acme", "role": "requested",
        "owner": person(0xA1).1.as_str(), "at": 1, "repos": ["github.com/o/shared"] } } });
    write_private(&home.projects(), known.to_string().as_bytes()).unwrap();
    Victim::start(home, id).await
}

/// Alice, who owns `p`.
pub async fn owner(tag: &str) -> Victim {
    let v = owner_untold(tag).await;
    v.tell(v.directory(&sw_model::space::own_space(&v.id), &[]));
    v.devices(1).await;
    v
}

/// The same before the node listed anything.
pub async fn owner_untold(tag: &str) -> Victim {
    let (identity, id) = person(0xA1);
    let home = home_for(tag, &identity).await;
    let known = json!({ "projects": { "p": { "name": "Acme", "role": "owner",
        "owner": id.as_str(), "at": 1 } } });
    write_private(&home.projects(), known.to_string().as_bytes()).unwrap();
    Victim::start(home, id).await
}
