//! This Device's work board to each project, and the others' boards in. A board is sealed to
//! verified Devices only; the node learns when it came and how large it is, not what it says.

use std::collections::BTreeMap;

use data_encoding::HEXLOWER;
use sw_model::Cid;
use sw_model::work::Work;
use sw_protocol::body::Audience;
use sw_protocol::gate::{BoundDevice, verify_pad};
use sw_protocol::pad::{Recipient, open_work, seal_work};
use sw_protocol::payload::pad::pad_limits;
use sw_protocol::payload::{PadReceipt, Payload, WorkBoard, WorkItem, WorkText};
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;

use super::apps::is_app;
use super::devices::name_among;
use super::pad_in::signal_hex;
use super::work::WORK_LEASE_S;
use super::{Daemon, now_ms};
use crate::adapters::CitadelIdentity;
use crate::frame::{sanitize, sanitize_bounded};
use crate::work::state::{Source, WorkState};

/// The board is sent again this often while it says something, within its 30-minute life.
const RENEW_MS: u64 = 10 * 60 * 1000;
/// At most one board per project in this time.
const SPACING_MS: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Sent {
    at: u64,
    items: Vec<WorkItem>,
    to: Vec<Cid>,
}

#[derive(Debug)]
pub(crate) struct WorkDesk {
    pub(crate) state: WorkState,
    pub(super) show: super::show_report::ShowDesk,
    sent: BTreeMap<String, Sent>,
    /// Boards the node has not answered for yet: message id → project.
    unanswered: BTreeMap<String, String>,
    started_ms: u64,
}

impl WorkDesk {
    pub(crate) fn new(now: u64) -> Self {
        Self {
            state: WorkState::default(),
            show: super::show_report::ShowDesk::default(),
            sent: BTreeMap::new(),
            unanswered: BTreeMap::new(),
            started_ms: now,
        }
    }
}

impl Daemon {
    /// Sends each project the board it should have by now.
    pub(super) fn work_tick(&mut self, now: u64) {
        self.work.state.prune(now);
        self.report_collisions();
        if !self.online {
            return;
        }
        self.show_tick(now);
        let projects: Vec<String> = self.roster.keys().cloned().collect();
        for project in projects {
            if let Err(e) = self.send_board(&project, now) {
                log::warn!("work board for {project}: {e}");
            }
        }
    }

    fn items_for(&self, project: &str) -> Vec<WorkItem> {
        let own = project == self.own_project();
        let mine = self.work.state.mine();
        mine.filter(|m| own || self.projects.links(project, &m.work.repo))
            .map(|m| WorkItem::new(m.work.clone(), m.since))
            .collect()
    }

    fn send_board(&mut self, project: &str, now: u64) -> Result<(), String> {
        let items = self.items_for(project);
        let own_cid = self.cid.ok_or("no session")?;
        let devices = &self.roster[project];
        let to: Vec<Cid> = devices
            .iter()
            .map(|d| d.cid)
            .filter(|c| *c != own_cid)
            .take(pad_limits::KEYS)
            .collect();
        let due = match self.work.sent.get(project) {
            // What an earlier run announced must end once its agents had time to come back.
            None => !items.is_empty() || now >= self.work.started_ms + WORK_LEASE_S * 1000,
            Some(s) if now < s.at + SPACING_MS => false,
            Some(s) if items.is_empty() => !s.items.is_empty(),
            Some(s) => s.items != items || s.to != to || now >= s.at + RENEW_MS,
        };
        if !due {
            return Ok(());
        }
        let sent = Sent {
            at: now,
            items: items.clone(),
            to: to.clone(),
        };
        self.work.sent.insert(project.to_owned(), sent);
        if to.is_empty() {
            return Ok(());
        }
        let recipients: Vec<Recipient<'_>> = devices
            .iter()
            .filter(|d| to.contains(&d.cid))
            .map(|d| Recipient {
                cid: d.cid,
                seal_pk: &d.seal_pk,
            })
            .collect();
        let text = WorkText { agents: items };
        let body = seal_work(&text, (project, own_cid), &recipients, &mut self.entropy)
            .map_err(|e| format!("{e:?}"))?;
        let payload = Payload::WorkBoard(WorkBoard {
            project: project.to_owned(),
            body,
            proof: Bytes(self.own_proof()?),
        });
        let outbound = self.outbound.as_mut().ok_or("no session")?;
        let bytes = outbound
            .sign(
                &self.keys.sign,
                Audience::Node,
                payload,
                now,
                &mut self.entropy,
            )
            .map_err(|e| format!("{e:?}"))?;
        let id = signal_hex(&bytes)?;
        self.work.unanswered.insert(id, project.to_owned());
        self.send(bytes);
        Ok(())
    }

    /// The node's receipt for a board; a refused one is sent again. `false` if it is not one.
    pub(super) fn work_receipt(&mut self, r: &PadReceipt) -> bool {
        let Some(project) = self.work.unanswered.remove(&HEXLOWER.encode(&r.id)) else {
            return false;
        };
        if !r.stored {
            let why = r.reason.as_deref().unwrap_or("no reason");
            log::warn!("the node refused this device's work board for {project}: {why}");
            if let Some(s) = self.work.sent.get_mut(&project) {
                // Never equal to a real list of recipients: due again after the spacing.
                s.to = vec![0];
            }
        }
        true
    }

    pub(super) fn on_board(&mut self, bytes: &[u8]) {
        if let Err(why) = self.board_in(bytes) {
            log::warn!("refused a work board: {why}");
        }
    }

    fn board_in(&mut self, bytes: &[u8]) -> Result<(), String> {
        let issuer = &self.signed_in.as_ref().ok_or("not signed in")?.issuer_pk;
        let own_cid = self.cid.ok_or("no session")?;
        let message = SwMessage::from_bytes(bytes).map_err(|e| format!("{e:?}"))?;
        let (v, device) = verify_pad(&message, issuer, &CitadelIdentity, now_ms())
            .map_err(|e| format!("{e:?}"))?;
        let Payload::WorkBoard(b) = v.body.payload else {
            return Err("not a work board".into());
        };
        if is_app(&device) {
            return Err("an app announces no work".into());
        }
        let roster = self.roster.get(&b.project).ok_or("an unknown project")?;
        // By its key: it may have enrolled again, with another proof, since the node listed it.
        let same = |d: &BoundDevice| (d.cid, &d.sign_pk) == (device.cid, &device.sign_pk);
        if !roster.iter().any(same) {
            return Err("from a device that is not in the project".into());
        }
        let text = open_work(&b.body, (&b.project, device.cid), own_cid, &self.keys.kem)
            .map_err(|e| format!("{e:?}"))?;
        let from = Source {
            cid: device.cid,
            id_fp: device.id_fp.as_str().to_owned(),
            device: name_among(&device, roster),
        };
        let agents = text.agents.iter();
        let items = agents.map(|i| (cleaned(i.work()), i.since)).collect();
        self.work
            .state
            .board_in(&b.project, from, v.body.iat, v.body.exp, items);
        self.show_shared(&b.project);
        Ok(())
    }

    /// Shows of the project's boards what this user shares with it now.
    pub(super) fn show_shared(&mut self, project: &str) {
        let own = project == self.own_project();
        let shares = |repo: &str| own || self.projects.links(project, repo);
        self.work.state.show_shared(project, shares);
        self.report_collisions();
    }
}

/// Another agent's text without control sequences.
fn cleaned(w: Work) -> Work {
    let long = |t: &str| sanitize_bounded(t, sw_model::work::work_limits::FILE_BYTES);
    Work {
        agent: sanitize(&w.agent),
        repo: sanitize(&w.repo),
        branch: w.branch.as_deref().map(sanitize),
        files: w.files.iter().map(|f| long(f)).collect(),
        summary: sanitize(&w.summary),
    }
}
