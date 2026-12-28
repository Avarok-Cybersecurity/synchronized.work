//! The Citadel account this Device logs in to. Its name is chosen once, before the account is
//! registered, and kept beside the keys it belongs to. Then this Device's enrolment there.

use std::time::Duration;

use citadel_sdk::prelude::{BackendType, WebSocketEndpoint};
use sw_model::IdFp;
use sw_protocol::gate::verify_proof;
use sw_protocol::payload::PadDirectory;

use super::{Daemon, now_ms};
use crate::adapters::CitadelIdentity;
use crate::home::{read_private, write_private};
use crate::outbound::proof_is_current;
use crate::session::{CitadelSession, SessionSettings};

/// How long the node has to list a Device it knows.
const ENROL_ANSWER_MS: u64 = 30_000;

impl Daemon {
    /// Starts the Citadel session once signed in (and only once).
    pub(crate) fn ensure_session(&mut self) -> Result<(), String> {
        if self.session.is_some() {
            return Ok(());
        }
        let Some(signed_in) = &self.signed_in else {
            return Ok(());
        };
        let username = self.account_name(&signed_in.id_fp)?;
        let endpoint = WebSocketEndpoint::parse(&self.config.server).map_err(|e| e.to_string())?;
        let backend_dir = self.home.citadel_backend().to_string_lossy().into_owned();
        let settings = SessionSettings {
            endpoint,
            username,
            password: self.keys.citadel_password.clone(),
            backend: BackendType::Filesystem(backend_dir),
            reconnect_delay: Duration::from_secs(self.config.reconnect_delay_s),
            stun_servers: self.config.stun_servers.clone(),
            cert_verification: self.config.cert_verification().map_err(|e| e.to_string())?,
        };
        let (session, done) = CitadelSession::start(settings)?;
        tokio::spawn(async move {
            log::warn!("the Citadel node ended: {:?}", done.await);
        });
        self.watch = Some(session.watcher());
        self.session = Some(session);
        Ok(())
    }

    pub(super) fn account_name(&self, id_fp: &IdFp) -> Result<String, String> {
        let path = self.home.account();
        if let Some(bytes) = read_private(&path).map_err(|e| e.to_string())? {
            return String::from_utf8(bytes).map_err(|e| format!("keys/account: {e}"));
        }
        // An enrolled home without the file is 0.2.0's: its account has the old name.
        let enrolled = read_private(&self.home.enrol_proof()).map_err(|e| e.to_string())?;
        let name = if enrolled.is_some() {
            self.config.legacy_username(id_fp)
        } else {
            self.config.device_username(id_fp, &self.keys.tag())
        }
        .map_err(|e| e.to_string())?;
        write_private(&path, name.as_bytes()).map_err(|e| e.to_string())?;
        Ok(name)
    }

    pub(super) fn enrol_message(&mut self, assertion: &[u8]) -> Result<Vec<u8>, String> {
        let outbound = self.outbound.as_mut().ok_or("no session")?;
        outbound
            .enrol(
                &self.keys.sign,
                self.keys.kem.encapsulation_key(),
                assertion,
                now_ms(),
                &mut self.entropy,
            )
            .map_err(|e| format!("{e:?}"))
    }

    /// Whether the stored ENROL announces the keys this Device has.
    pub(super) fn enrolled(&self) -> bool {
        let stored = read_private(&self.home.enrol_proof()).ok().flatten();
        stored.is_some_and(|p| {
            let (sign, seal) = (&self.keys.sign, &self.keys.kem);
            proof_is_current(&p, sign.public_key(), seal.encapsulation_key())
        })
    }

    /// Keeps this Device's ENROL once the node lists it. Until then a stored one stays: one
    /// the node never took, or signed after the assertion ran out, would replace a good one.
    pub(super) fn keep_enrolment(&self, d: &PadDirectory, issuer: &[u8]) {
        let stored = read_private(&self.home.enrol_proof()).ok().flatten();
        let own = |proof: &[u8]| {
            verify_proof(proof, issuer, &CitadelIdentity).is_ok_and(|b| {
                b.sign_pk == self.keys.sign.public_key()
                    && b.seal_pk == self.keys.kem.encapsulation_key()
                    && Some(b.cid) == self.cid
            })
        };
        let listed = d.members.iter().flatten().flat_map(|m| &m.proofs);
        let mine: Vec<&Vec<u8>> = listed.map(|p| &p.0).filter(|p| own(p)).collect();
        let Some(first) = mine.first() else {
            return;
        };
        if mine.iter().any(|p| stored.as_ref() == Some(*p)) {
            return;
        }
        match write_private(&self.home.enrol_proof(), first) {
            Ok(()) => log::info!("enrolled by assertion"),
            Err(e) => log::error!("the enrolment proof: {e}"),
        }
    }

    /// An enrolled Device is sent its directories as it connects. One that is not (its ENROL
    /// was lost, or the node was set up anew) enrols again, once per connection.
    pub(super) fn check_enrolment(&mut self, now: u64) {
        let waited = self
            .connected_ms
            .is_some_and(|at| now >= at + ENROL_ANSWER_MS);
        if !self.online || !waited || self.roster.contains_key(&self.own_project()) {
            return;
        }
        self.connected_ms = None;
        let Some(signed_in) = &self.signed_in else {
            return;
        };
        if now / 1000 >= signed_in.exp_s {
            log::error!(
                "the node does not list this device, and its sign-in is too old to enrol again: run `sw-mcp sign-in`"
            );
            return;
        }
        let blob = signed_in.blob.clone();
        log::warn!("the node does not list this device; enrolling again");
        match self.enrol_message(&blob) {
            Ok(proof) => self.send(proof),
            Err(e) => log::error!("ENROL: {e}"),
        }
    }
}
