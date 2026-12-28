//! What this app keeps on the member's computer, and forgetting all of it.

use ciborium::value::Value;
use sw_device::pin::IssuerPin;
use sw_protocol::cbor;

use super::boards::Boards;
use super::devices::Devices;
use super::faces::Without;
use super::held::Held;
use super::notes::Notes;
use super::ports::System;
use super::wire::List;
use super::{Out, Phase, Talk, online};

/// The issuer's pinned key: no secret, and kept when this app signs out, as the next sign-in is
/// held against it too.
pub const ISSUER: &str = "talk/issuer";
/// The keys and the sign-in.
pub const DEVICE: &str = "talk/device";
/// The notes and the Devices they name.
pub const NOTES: &str = "talk/notes";

/// The host's agent keeps values up to 256 KiB.
const NOTES_BYTES: usize = 200 * 1024;
/// Kept at most this often.
const SPACING_MS: u64 = 1000;

#[derive(Debug, Default)]
pub(super) struct Save {
    changed: bool,
    last_ms: u64,
}

impl Save {
    pub fn due(&self) -> bool {
        self.changed
    }

    pub fn changed(&mut self) {
        self.changed = true;
    }
}

const BAD_NOTES: &str = "the notes kept here cannot be read";

impl Talk {
    /// The issuer first, then the keys, then the notes: each read asks for the next.
    pub(super) fn kept(
        &mut self,
        key: &'static str,
        value: Result<Option<Vec<u8>>, String>,
        system: &mut dyn System,
    ) {
        let read = match value {
            Err(why) => Err(why),
            Ok(value) => self.take_kept(key, value.as_deref()),
        };
        match read {
            Err(why) => self.phase = Phase::Unreadable(why),
            Ok(Some(next)) => self.out.push(Out::Read(next)),
            Ok(None) => {
                if let Some(cid) = self.line.cid() {
                    self.online(cid, system);
                }
            }
        }
    }

    /// What to read next, if anything.
    fn take_kept(
        &mut self,
        key: &'static str,
        value: Option<&[u8]>,
    ) -> Result<Option<&'static str>, String> {
        match (key, value) {
            (ISSUER, value) => {
                let pin = value.map(IssuerPin::from_bytes).transpose();
                self.pin = pin.map_err(|why| format!("the sign-in server's key {why}"))?;
                Ok(Some(DEVICE))
            }
            (DEVICE, None) => {
                self.phase = Phase::Without(Without::NeverSignedIn, None);
                Ok(None)
            }
            (DEVICE, Some(bytes)) => {
                let held = Box::new(Held::from_bytes(bytes)?);
                self.phase = Phase::Signed {
                    held,
                    leaving: false,
                };
                Ok(Some(NOTES))
            }
            (NOTES, Some(bytes)) => {
                let read = cbor::decode(bytes).ok().and_then(List::of);
                let (devices, notes) = read
                    .and_then(|mut l| {
                        let devices = Devices::from_value(l.next()?)?;
                        Some((devices, Notes::from_value(l.next()?)?))
                    })
                    .ok_or(BAD_NOTES)?;
                (self.devices, self.notes) = (devices, notes);
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    pub(super) fn reread(&mut self) {
        self.phase = Phase::Reading;
        self.out.push(Out::Read(ISSUER));
    }

    pub(super) fn signed_in(&mut self, held: Box<Held>, system: &mut dyn System) {
        let pin = self.pin.as_ref().map(IssuerPin::to_bytes).transpose();
        match pin {
            Ok(Some(pin)) => self.out.push(Out::Write(ISSUER, pin)),
            Ok(None) => {}
            Err(e) => self.out.push(Out::Log(format!("the issuer's key: {e:?}"))),
        }
        self.phase = Phase::Signed {
            held,
            leaving: false,
        };
        self.keep_device();
        if let Some(cid) = self.line.cid() {
            self.online(cid, system);
        }
    }

    pub(super) fn keep_device(&mut self) {
        let Phase::Signed { held, .. } = &self.phase else {
            return;
        };
        self.out.push(match held.to_bytes() {
            Ok(bytes) => Out::Write(DEVICE, bytes.to_vec()),
            Err(why) => Out::Log(format!("the sign-in is not kept: {why}")),
        });
    }

    pub(super) fn keep_if_due(&mut self) {
        if self.save.changed && self.now.ms >= self.save.last_ms + SPACING_MS {
            self.keep_notes();
        }
    }

    /// Also when the app closes.
    pub fn close(&mut self) -> Vec<Out> {
        if self.save.changed {
            self.keep_notes();
        }
        std::mem::take(&mut self.out)
    }

    fn keep_notes(&mut self) {
        self.save = Save {
            changed: false,
            last_ms: self.now.ms,
        };
        if !matches!(self.phase, Phase::Signed { .. }) {
            return;
        }
        let mut notes = self.notes.to_value();
        let mut less = 0;
        loop {
            match cbor::encode(&Value::Array(vec![self.devices.to_value(), notes])) {
                Ok(bytes) if bytes.len() <= NOTES_BYTES => {
                    return self.out.push(Out::Write(NOTES, bytes));
                }
                Ok(_) if less < self.notes.len() => {
                    less += (self.notes.len() - less).div_ceil(8);
                    notes = self.notes.without_oldest(less);
                }
                Ok(_) => {
                    return self
                        .out
                        .push(Out::Log("the devices are too many to keep".into()));
                }
                Err(e) => return self.out.push(Out::Log(format!("the notes: {e:?}"))),
            }
        }
    }

    /// Deletes the keys, the sign-in and every note, here and in the page.
    pub(super) fn forget(&mut self, why: Without) {
        self.phase = Phase::Without(why, None);
        self.notes.clear();
        self.devices = Devices::default();
        self.boards = Boards::default();
        self.queue.clear();
        self.sending.clear();
        self.save = Save::default();
        self.unkept = None;
        self.line = online::Line::at(self.line.cid());
        self.out.extend([Out::Forget(DEVICE), Out::Forget(NOTES)]);
    }
}
