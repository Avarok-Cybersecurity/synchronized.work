//! What the node relays to this app, verified end to end before anything of it is kept. A
//! message that fails a check is dropped, and why is said to the host's log.

use data_encoding::HEXLOWER;
use sw_device::CitadelIdentity;
use sw_model::Cid;
use sw_protocol::gate::{
    BoundDevice, SignedInFor, Verified, verify_pad, verify_proof, verify_sign_out,
};
use sw_protocol::pad::{PadOpenError, Place, open_text, open_work};
use sw_protocol::payload::{PadAck, PadDirectory, PadNote, PadScope, PadText, Payload, WorkBoard};
use sw_protocol::signed::SwMessage;

use super::boards::Board;
use super::devices::Devices;
use super::held::Held;
use super::notes::{Answer, Note, Notes, Reply};
use super::ports::Now;

/// The characters the page takes for one text.
const TEXT_CHARS: usize = 8192;
const COPIED: &str = "its text was written by somebody else, or for another place";

/// What a relayed message was about, beyond what it changed in the records.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Heard {
    Kept,
    /// Another of this Person's Devices signed this app out: its name, and when.
    SignedOut {
        by: String,
    },
    Board {
        from: String,
        board: Board,
    },
}

pub(super) struct Reader<'a> {
    pub held: &'a Held,
    pub cid: Cid,
    pub now: Now,
    /// This Person's own space.
    pub project: &'a str,
    pub devices: &'a mut Devices,
    pub notes: &'a mut Notes,
}

fn said(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

impl Reader<'_> {
    pub fn signed(&mut self, message: &SwMessage) -> Result<Heard, String> {
        if matches!(message, SwMessage::Signed { typ: 26, .. }) {
            return self.sign_out(message);
        }
        let (v, device) =
            verify_pad(message, &self.held.issuer, &CitadelIdentity, self.now.ms).map_err(said)?;
        if device.id_fp != self.held.me {
            return Err("from another person".into());
        }
        let kid = HEXLOWER.encode(&v.kid);
        if self.devices.is_signed_out(&kid) {
            return Err("from a device that was signed out".into());
        }
        let id = HEXLOWER.encode(&v.signal_id);
        match &v.body.payload {
            Payload::PadNote(n) if n.project == self.project => self.note(&id, n, &v, &device),
            Payload::PadAck(a) if a.project == self.project => self.ack(a, &v, &device),
            Payload::WorkBoard(b) if b.project == self.project => self.board(b, &v, &device),
            _ => Err("not of this person's own space".into()),
        }
    }

    fn note(
        &mut self,
        id: &str,
        n: &PadNote,
        v: &Verified,
        device: &BoundDevice,
    ) -> Result<Heard, String> {
        if n.scope != PadScope::All {
            return Err("a note for other members".into());
        }
        let text = open_text(&n.body, self.cid, &self.held.keys.kem).map_err(said)?;
        let (text, named) = self.unbound(text, v, None)?.named(&v.kid);
        let from = self.devices.saw(device);
        let agent = named.from.map(|a| a.agent.to_string());
        self.devices.heard(&from, v.body.iat, agent.as_deref());
        let note = Note {
            from,
            agent,
            own: false,
            to: n
                .body
                .keys
                .iter()
                .map(|k| k.cid)
                .filter(|c| *c != self.cid)
                .collect(),
            agents: named
                .to
                .into_iter()
                .map(|a| (a.tag, a.agent.to_string()))
                .collect(),
            at_ms: v.body.iat,
            exp_ms: v.body.exp,
            text: shown_text(&text),
            answers: Vec::new(),
        };
        self.notes.insert(id, note);
        Ok(Heard::Kept)
    }

    fn ack(&mut self, a: &PadAck, v: &Verified, device: &BoundDevice) -> Result<Heard, String> {
        if device.signed_in_for == SignedInFor::App {
            return Err("an acknowledgement from an app".into());
        }
        let (reply, agent) = match &a.reply {
            None => (Reply::None, None),
            Some(sealed) => match open_text(sealed, self.cid, &self.held.keys.kem) {
                Err(PadOpenError::NotForMe) => (Reply::Sealed, None),
                Err(e) => return Err(said(e)),
                Ok(text) => {
                    let (text, named) = self.unbound(text, v, Some(&a.note_id))?.named(&v.kid);
                    let agent = named.from.map(|a| a.agent.to_string());
                    // One that only says who acknowledged has no text.
                    let reply = match text.body.is_empty() && agent.is_some() {
                        true => Reply::None,
                        false => Reply::Text(text.body),
                    };
                    (reply, agent)
                }
            },
        };
        let by = self.devices.saw(device);
        self.devices.heard(&by, v.body.iat, agent.as_deref());
        let answer = Answer {
            by,
            agent,
            at_ms: v.body.iat,
            reply,
        };
        self.notes.answer(&HEXLOWER.encode(&a.note_id), answer);
        Ok(Heard::Kept)
    }

    fn board(
        &mut self,
        b: &WorkBoard,
        v: &Verified,
        device: &BoundDevice,
    ) -> Result<Heard, String> {
        if device.signed_in_for == SignedInFor::App {
            return Err("an app announces no work".into());
        }
        let place = (b.project.as_str(), device.cid);
        let text = open_work(&b.body, place, self.cid, &self.held.keys.kem).map_err(said)?;
        let from = self.devices.saw(device);
        self.devices.heard(&from, v.body.iat, None);
        let board = Board {
            at_ms: v.body.iat,
            exp_ms: v.body.exp,
            items: text.agents,
        };
        Ok(Heard::Board { from, board })
    }

    fn unbound(
        &self,
        text: PadText,
        v: &Verified,
        about: Option<&[u8; 32]>,
    ) -> Result<PadText, String> {
        let place = Place {
            project: self.project,
            writer: &v.kid,
            about,
        };
        text.unbound(place).ok_or_else(|| COPIED.into())
    }

    fn sign_out(&mut self, message: &SwMessage) -> Result<Heard, String> {
        let (by, target) =
            verify_sign_out(message, &self.held.issuer, &CitadelIdentity).map_err(said)?;
        if by.id_fp != self.held.me {
            return Err("from another person".into());
        }
        // A Device signed out earlier cannot sign the others out, now or with an old message.
        let by_kid = self.devices.saw(&by);
        if self.devices.is_signed_out(&by_kid) {
            return Err("signed by a device that was signed out itself".into());
        }
        if target.sign_pk == self.held.keys.sign.public_key() {
            return Ok(Heard::SignedOut {
                by: self.devices.name(&by_kid),
            });
        }
        let gone = self.devices.saw(&target);
        self.devices.signed_out(&gone, self.now.ms);
        self.notes.all_changed();
        Ok(Heard::Kept)
    }

    /// The Devices the node lists, each proven by the issuer; this app's own proof if it is one.
    pub fn directory(&mut self, d: &PadDirectory) -> Option<Vec<u8>> {
        let mut own = None;
        let listed = d
            .members
            .iter()
            .flatten()
            .filter(|m| m.id_fp == self.held.me);
        for proof in listed.flat_map(|m| &m.proofs) {
            let Ok(b) = verify_proof(&proof.0, &self.held.issuer, &CitadelIdentity) else {
                continue;
            };
            if b.id_fp != self.held.me {
                continue;
            }
            if b.sign_pk == self.held.keys.sign.public_key() {
                if b.cid == self.cid && b.seal_pk == self.held.keys.kem.encapsulation_key() {
                    own = Some(proof.0.clone());
                }
            } else {
                self.devices.saw(&b);
            }
        }
        self.notes.all_changed();
        own
    }
}

/// A note as it is shown: its text, then what it refers to.
fn shown_text(text: &PadText) -> String {
    let refs = text.refs.iter().map(|r| format!("\n{r}"));
    let refs: String = refs.collect();
    let gap = if refs.is_empty() || text.body.is_empty() {
        ""
    } else {
        "\n"
    };
    let whole = format!("{}{gap}{refs}", text.body);
    match whole.char_indices().nth(TEXT_CHARS) {
        None => whole,
        Some(_) => whole.chars().take(TEXT_CHARS - 1).chain(['…']).collect(),
    }
}
