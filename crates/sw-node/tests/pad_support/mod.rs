//! A three-member project for the scratchpad tests: Alice owns `p` (aware, auto-admit), Bob
//! and Carol joined it; each has one Device enrolled by assertion from the testkit issuer.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

mod sent;

use std::collections::BTreeMap;

use sw_model::Cid;
use sw_model::tier::{JoinPolicy, TierName};
use sw_node::core::{Effect, NodeCore, NodeRefusal};
use sw_protocol::pad::{Recipient, seal_text};
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::{PadDevice, issuer};

pub use sent::*;

pub const NOW: u64 = 1_795_000_000_000;
pub const HOUR: u64 = 3_600_000;

pub struct Pad {
    pub node: NodeCore,
    pub a: PadDevice,
    pub b: PadDevice,
    pub c: PadDevice,
    /// Enrolled, never joined `p`.
    pub d: PadDevice,
    /// Alice's second and third machines, not enrolled until a test does it.
    pub e: PadDevice,
    pub f: PadDevice,
    pub stored: BTreeMap<String, Vec<u8>>,
    nonce: u8,
}

fn hello() -> Vec<u8> {
    SwMessage::Unsigned(Payload::Hello(Hello {
        protocol_version: 1,
        endpoint_kind: HelloKind::Device,
        client_build: "test".into(),
    }))
    .to_bytes()
    .unwrap()
}

fn task(op: TaskOp, fields: TaskFields) -> Payload {
    Payload::TaskWrite(TaskWrite {
        op,
        task_id: "p".into(),
        fields,
    })
}

impl Pad {
    pub fn new(rules: sw_node::core::Rules) -> Self {
        let mut w = Self {
            node: NodeCore::new(rules),
            a: PadDevice::new(1, 11, 101, NOW),
            b: PadDevice::new(2, 12, 102, NOW),
            c: PadDevice::new(3, 13, 103, NOW),
            d: PadDevice::new(4, 14, 104, NOW),
            e: PadDevice::new(1, 15, 105, NOW),
            f: PadDevice::new(1, 16, 106, NOW),
            stored: BTreeMap::new(),
            nonce: 0,
        };
        for cid in [101, 102, 103, 104] {
            w.online(cid);
        }
        for who in 1..=4 {
            let proof = w.dev(who).proof.clone();
            w.raw(sw_node_cid(&proof), &proof).unwrap();
        }
        let create = TaskFields {
            title: Some("project".into()),
            visibility: Some(sw_model::Visibility::Members),
            ..TaskFields::EMPTY
        };
        let open = TaskFields {
            tier: Some(TierName::Aware),
            join_policy: Some(JoinPolicy::Auto { max_coworkers: 8 }),
            ..TaskFields::EMPTY
        };
        w.send(1, task(TaskOp::Create, create), 60_000).unwrap();
        w.send(1, task(TaskOp::Update, open), 60_000).unwrap();
        for who in [2, 3] {
            let token = [who; 32];
            let invite = Payload::Invite(Invite {
                project: "p".into(),
                token_hash: sw_protocol::invite::token_hash(&token),
                exp: NOW + HOUR,
            });
            w.send(1, invite, 60_000).unwrap();
            let join = Payload::JoinRequest(JoinRequest {
                task_id: "p".into(),
                note: "joining".into(),
                readiness: sw_model::readiness::Readiness::from_permille(1000).unwrap(),
                agent_id: None,
                invite: Some(token),
            });
            w.send(who, join, 60_000).unwrap();
        }
        w
    }

    pub fn standard() -> Self {
        let mut rules = crate::support::rules(&issuer());
        rules.limits.pad_rate_per_min = 10;
        rules.limits.pad_pending_max = 50;
        let mut w = Self::new(rules);
        let policy = Payload::PadPolicy(PadPolicy {
            project: "p".into(),
            retention_ms: 24 * HOUR,
        });
        w.send(1, policy, 60_000).unwrap();
        w
    }

    pub fn dev(&self, who: u8) -> &PadDevice {
        match who {
            1 => &self.a,
            2 => &self.b,
            3 => &self.c,
            4 => &self.d,
            5 => &self.e,
            _ => &self.f,
        }
    }

    pub fn online(&mut self, cid: Cid) -> Vec<(Cid, Vec<u8>)> {
        let mut effects = self.node.connected(cid, NOW);
        effects.extend(self.node.received(cid, &hello(), NOW).unwrap());
        self.apply(effects)
    }

    pub fn apply(&mut self, effects: Vec<Effect>) -> Vec<(Cid, Vec<u8>)> {
        let mut sent = Vec::new();
        for e in effects {
            match e {
                Effect::Put { key, value } => {
                    self.stored.insert(key, value);
                }
                Effect::Delete { key } => {
                    self.stored.remove(&key);
                }
                Effect::Send { to, bytes } => sent.push((to, bytes)),
            }
        }
        sent
    }

    pub fn raw(&mut self, cid: Cid, bytes: &[u8]) -> Result<Vec<(Cid, Vec<u8>)>, NodeRefusal> {
        let effects = self.node.received(cid, bytes, NOW)?;
        Ok(self.apply(effects))
    }

    pub fn signed(&mut self, who: u8, payload: Payload, life: u64) -> Vec<u8> {
        self.nonce += 1;
        let n = self.nonce;
        self.dev(who).signed(payload, NOW, life, n)
    }

    pub fn send(
        &mut self,
        who: u8,
        payload: Payload,
        life: u64,
    ) -> Result<Vec<(Cid, Vec<u8>)>, NodeRefusal> {
        let bytes = self.signed(who, payload, life);
        let cid = self.dev(who).cid;
        self.raw(cid, &bytes)
    }

    /// Opens a session for `who`'s Device and enrols it.
    pub fn enrol(&mut self, who: u8) -> Vec<(Cid, Vec<u8>)> {
        let (cid, proof) = (self.dev(who).cid, self.dev(who).proof.clone());
        self.online(cid);
        self.raw(cid, &proof).unwrap()
    }

    pub fn recipients(&self, to: &[u8]) -> Vec<Recipient<'_>> {
        to.iter()
            .map(|t| Recipient {
                cid: self.dev(*t).cid,
                seal_pk: self.dev(*t).kem.encapsulation_key(),
            })
            .collect()
    }

    /// A note from `who` sealed to `to`'s Devices.
    pub fn note(&mut self, who: u8, to: &[u8], scope: PadScope) -> Vec<u8> {
        self.note_in("p", who, to, scope)
    }

    pub fn note_in(&mut self, project: &str, who: u8, to: &[u8], scope: PadScope) -> Vec<u8> {
        let targets: &[u8] = if scope == PadScope::All { &[] } else { to };
        self.note_with(project, who, to, scope, targets)
    }

    /// A note sealed to the Devices `sealed`, naming the Persons of `to`.
    pub fn note_for(&mut self, who: u8, sealed: &[u8], to: &[u8]) -> Vec<u8> {
        self.note_with("p", who, sealed, PadScope::Members, to)
    }

    fn note_with(
        &mut self,
        project: &str,
        who: u8,
        to: &[u8],
        scope: PadScope,
        targets: &[u8],
    ) -> Vec<u8> {
        let recipients = self.recipients(to);
        let text = PadText {
            body: "free to merge".into(),
            refs: vec![],
        };
        let body = seal_text(&text, &recipients, &mut LabelledEntropy::new("n")).unwrap();
        let targets = targets.iter().map(|t| self.dev(*t).id_fp()).collect();
        let proof = Bytes(self.dev(who).proof.clone());
        let payload = Payload::PadNote(PadNote {
            project: project.into(),
            scope,
            to: targets,
            body,
            proof,
        });
        self.signed(who, payload, HOUR)
    }

    pub fn ack(&mut self, who: u8, note_id: [u8; 32]) -> Vec<u8> {
        self.ack_in("p", who, note_id)
    }

    pub fn ack_in(&mut self, project: &str, who: u8, note_id: [u8; 32]) -> Vec<u8> {
        let proof = Bytes(self.dev(who).proof.clone());
        let payload = Payload::PadAck(PadAck {
            project: project.into(),
            note_id,
            reply: None,
            proof,
        });
        self.signed(who, payload, HOUR)
    }
}
