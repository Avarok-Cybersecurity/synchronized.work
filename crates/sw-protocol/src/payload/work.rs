//! Who is working on what (25) and signing a Device out (26). A board travels sealed to the
//! Devices that may read it, like a note: the node sees who sent it, when and how large it is,
//! never a repository, a branch or a file name.

use sw_model::work::{Work, work_limits as w};

use super::pad::PadSealed;
use crate::WireError;
use crate::cbor;
use crate::wire::{Bytes, Wire as _, wire_text};

/// Limits of a board (SSOT for every party).
pub mod board_limits {
    /// Agents one Device lists on one board.
    pub const AGENTS: usize = 32;
    /// The sealed text, encoded: with 48 recipients the message still fits one 128 KiB
    /// Durable Object value.
    pub const TEXT_BYTES: usize = 12 * 1024;
    /// The longest `exp - iat`: a Device that vanishes stops being shown after this.
    pub const LIFETIME_MS: u64 = 30 * 60 * 1000;
}

wire_text! {
    /// One agent's work as a board carries it (`sw_model::work::Work`, and when it began).
    pub struct WorkItem {
        agent: String,
        repo: String,
        branch: Option<String>,
        files: Vec<String>,
        summary: String,
        since: u64,
    }
}

impl WorkItem {
    pub fn new(work: Work, since: u64) -> Self {
        Self {
            agent: work.agent,
            repo: work.repo,
            branch: work.branch,
            files: work.files,
            summary: work.summary,
            since,
        }
    }

    pub fn work(&self) -> Work {
        Work {
            agent: self.agent.clone(),
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            files: self.files.clone(),
            summary: self.summary.clone(),
        }
    }

    /// Whether every field is within its limit.
    pub fn check(&self) -> Result<(), WireError> {
        let ok = (1..=w::AGENT_BYTES).contains(&self.agent.len())
            && (1..=w::REPO_BYTES).contains(&self.repo.len())
            && self
                .branch
                .as_ref()
                .is_none_or(|b| b.len() <= w::BRANCH_BYTES)
            && self.files.len() <= w::FILES
            && self.files.iter().all(|f| f.len() <= w::FILE_BYTES)
            && self.summary.len() <= w::SUMMARY_BYTES;
        if ok {
            Ok(())
        } else {
            Err(WireError::Length("a work item's limits"))
        }
    }
}

wire_text! {
    /// What a [`WorkBoard`] opens to: everything this Device's agents are doing in the
    /// project. An empty list is a release.
    pub struct WorkText {
        agents: Vec<WorkItem>,
    }
    check = WorkText::check;
}

impl WorkText {
    fn check(&self) -> Result<(), WireError> {
        for item in &self.agents {
            item.check()?;
        }
        if self.agents.len() <= board_limits::AGENTS
            && cbor::encode(&self.to_value())?.len() <= board_limits::TEXT_BYTES
        {
            Ok(())
        } else {
            Err(WireError::Length("a work board"))
        }
    }
}

wire_text! {
    /// 25 `WORK_BOARD`, Device-signed: replaces the board this Device last sent to `project`.
    /// `proof` is the sender's ENROL by assertion, as in a note.
    pub struct WorkBoard {
        project: String,
        body: PadSealed,
        proof: Bytes,
    }
}

wire_text! {
    /// 26 `SIGN_OUT`, Device-signed: the signer's Person removes one of their Devices, by its
    /// signing key: this one, or another. The key can never enrol again.
    pub struct SignOut {
        kid: [u8; 32],
        /// The ENROL of the Device it removes: only a Device this Person has, or had, can be.
        target: Bytes,
        proof: Bytes,
    }
}
