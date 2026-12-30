//! This app as a Device on the session its host holds: it enrols by its assertion, asks who
//! else is there, and takes what is relayed to it.

use sw_device::outbound::{Outbound, enrolled_at_ms};
use sw_model::Cid;
use sw_model::space::own_space;
use sw_protocol::payload::{PadDirectory, Payload};
use sw_protocol::signed::SwMessage;

use super::faces::Without;
use super::inbound::{Heard, Reader};
use super::ports::{Drawn, System};
use super::{Out, Phase, Talk};

/// How long the node may take to list this app before it enrols again.
const ANSWER_MS: u64 = 10_000;
/// Enrolments on one connection.
const TRIES: u8 = 1;

/// What is known of who is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    Unconnected,
    /// Connected, and the node has not answered yet.
    Asking,
    /// The node answered, and does not list this app.
    Unknown,
    Listed,
}

#[derive(Debug, Default)]
pub(super) struct Line {
    cid: Option<Cid>,
    pub outbound: Option<Outbound>,
    /// Whether the node lists this app.
    listed: bool,
    /// How often this app enrolled on this connection, and how long it waits to be listed.
    tries: u8,
    waited_ms: u64,
    /// How long the node keeps a note between one's own Devices.
    pub retention_ms: Option<u64>,
    /// Why the session stays down until the person asks for it.
    pub down: Option<String>,
    /// When the node last said anything.
    pub updated_ms: Option<u64>,
}

impl Line {
    pub fn at(cid: Option<Cid>) -> Self {
        Self {
            cid,
            ..Self::default()
        }
    }

    pub fn cid(&self) -> Option<Cid> {
        self.cid
    }

    pub fn down(&mut self, why: Option<String>) {
        *self = Self {
            down: why,
            updated_ms: self.updated_ms,
            ..Self::default()
        };
    }
}

impl Talk {
    /// Whether `m` is part of the conversation, rather than of a project's board.
    pub fn takes(m: &SwMessage) -> bool {
        match m {
            SwMessage::Signed { typ, .. } => matches!(typ, 18 | 19 | 25 | 26),
            SwMessage::Unsigned(Payload::PadDirectory(d)) => d.members.is_some(),
            SwMessage::Unsigned(Payload::PadReceipt(r)) => r.typ == 18,
            SwMessage::Unsigned(_) => false,
        }
    }

    pub(super) fn online(&mut self, cid: Cid, system: &mut dyn System) {
        self.line = Line {
            updated_ms: self.line.updated_ms,
            ..Line::at(Some(cid))
        };
        let Phase::Signed { held, .. } = &self.phase else {
            return;
        };
        self.line.outbound = Some(Outbound::new(held.me.clone(), cid));
        let (sign, seal) = (
            held.keys.sign.public_key(),
            held.keys.kem.encapsulation_key(),
        );
        let proof = held.proof.as_ref();
        if proof.is_none_or(|p| enrolled_at_ms(p, sign, seal).is_none()) {
            self.line.tries = 1;
            self.enrol(system);
        }
        self.ask_who_is_there();
        self.notes.all_changed();
    }

    fn enrol(&mut self, system: &mut dyn System) {
        let (Phase::Signed { held, .. }, Some(outbound)) = (&self.phase, &mut self.line.outbound)
        else {
            return;
        };
        if self.now.ms / 1000 >= held.until_s {
            return;
        }
        let seal = held.keys.kem.encapsulation_key();
        let enrol = Drawn::draw(system).and_then(|mut drawn| {
            outbound
                .enrol(
                    &held.keys.sign,
                    seal,
                    &held.assertion,
                    self.now.ms,
                    &mut drawn,
                )
                .map_err(|e| format!("{e:?}"))
        });
        self.out.push(match enrol {
            Ok(bytes) => Out::Send(bytes),
            Err(why) => Out::Log(format!("ENROL: {why}")),
        });
    }

    pub(super) fn awaits_the_node(&self) -> bool {
        let waits = self.line.outbound.is_some() && !self.line.listed && self.line.tries <= TRIES;
        waits && matches!(self.phase, Phase::Signed { .. })
    }

    /// The node says nothing to a Device it does not know: one it forgot enrols again, once.
    pub(super) fn wait(&mut self, ms: u64, system: &mut dyn System) {
        if !self.awaits_the_node() {
            return;
        }
        self.line.waited_ms += ms;
        if self.line.waited_ms < ANSWER_MS {
            return;
        }
        self.line.waited_ms = 0;
        self.line.tries += 1;
        if self.line.tries <= TRIES {
            self.enrol(system);
            self.ask_who_is_there();
        }
    }

    pub(super) fn listing(&self) -> Listing {
        match (self.line.outbound.is_some(), self.line.listed) {
            (false, _) => Listing::Unconnected,
            (true, true) => Listing::Listed,
            (true, false) if self.is_unknown() => Listing::Unknown,
            (true, false) => Listing::Asking,
        }
    }

    /// The node was asked and does not list this app.
    pub(super) fn is_unknown(&self) -> bool {
        self.line.outbound.is_some() && !self.line.listed && self.line.tries > TRIES
    }

    fn ask_who_is_there(&mut self) {
        let Phase::Signed { held, .. } = &self.phase else {
            return;
        };
        let ask = SwMessage::Unsigned(Payload::PadDirectory(PadDirectory {
            project: own_space(&held.me),
            members: None,
            retention_ms: None,
        }));
        self.out.push(match ask.to_bytes() {
            Ok(bytes) => Out::Send(bytes),
            Err(e) => Out::Log(format!("PAD_DIRECTORY: {e:?}")),
        });
    }

    pub(super) fn message(&mut self, m: &SwMessage) {
        let (Phase::Signed { held, .. }, Some(cid)) = (&self.phase, self.line.cid) else {
            return;
        };
        let project = own_space(&held.me);
        let mut reader = Reader {
            held,
            cid,
            now: self.now,
            project: &project,
            devices: &mut self.devices,
            notes: &mut self.notes,
        };
        let heard = match m {
            SwMessage::Unsigned(Payload::PadDirectory(d)) if d.project == project => {
                let proof = reader.directory(d);
                self.line.retention_ms = d.retention_ms;
                self.listed(proof);
                Ok(Heard::Kept)
            }
            SwMessage::Unsigned(Payload::PadReceipt(r)) => {
                self.receipt(r);
                Ok(Heard::Kept)
            }
            SwMessage::Unsigned(_) => return,
            SwMessage::Signed { .. } => reader.signed(m),
        };
        match heard {
            Err(why) => return self.out.push(Out::Log(format!("refused a note: {why}"))),
            Ok(Heard::SignedOut { by }) => return self.forget(Without::SignedOutBy(by)),
            Ok(Heard::Board { from, board }) => self.boards.put(from, board),
            Ok(Heard::Kept) => {}
        }
        self.line.updated_ms = Some(self.now.ms);
        self.save.changed();
    }

    /// The node said who is there: this app among them, proven by `proof`, or not.
    fn listed(&mut self, proof: Option<Vec<u8>>) {
        self.line.listed = proof.is_some();
        let Phase::Signed { held, .. } = &mut self.phase else {
            return;
        };
        if proof.is_some() && held.proof != proof {
            held.proof = proof;
            self.keep_device();
        }
    }
}
