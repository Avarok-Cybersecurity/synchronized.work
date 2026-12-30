//! The scratchpad's sealed text ([`PadSealed`]): one random content key `K` per note or ack,
//! the text encrypted once under it, and `K` wrapped to each recipient Device with the
//! sw-wire [`Sealed`] envelope (ML-KEM-1024, HKDF-SHA3-256, AES-256-GCM). The node relays
//! it unread; a Device not among `keys` cannot open it.

use data_encoding::HEXLOWER;
use sw_crypto::{AEAD_NONCE_LEN, Entropy, KemSecretKey, Kid, aead_open, aead_seal, sha3_256};
use sw_model::Cid;
use zeroize::Zeroizing;

use crate::payload::pad::pad_limits;
use crate::payload::{ContentKey, KeyWrap, PadSealed, PadText, WorkText};
use crate::sealed::{SealError, Sealed};
use crate::wire::{Bytes, Wire};
use crate::{WireError, cbor};

/// Associated data of every scratchpad text ciphertext.
pub const PAD_AAD: &[u8] = b"sw/pad/1";
/// Begins the associated data of a work board's ciphertext, so neither opens as the other.
pub const WORK_AAD: &[u8] = b"sw/work/1";

/// A board's associated data names its project and its writer: nobody can sign another
/// Device's ciphertext as their own board, or move a board to another project.
fn work_aad(project: &str, from: Cid) -> Vec<u8> {
    let mut aad = WORK_AAD.to_vec();
    aad.extend(from.to_be_bytes());
    aad.extend(project.as_bytes());
    aad
}

/// Begins the reference that says whose text this is. It is a reference so that
/// a client that does not know it can still show the note.
const BIND_REF: &str = "sw-bind:1:";

/// Where a text belongs: its project, the Device that wrote it (`kid`) and, for a reply, the note.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub project: &'a str,
    pub writer: &'a Kid,
    pub about: Option<&'a [u8; 32]>,
}

impl Place<'_> {
    fn reference(&self) -> String {
        let mut text = self.writer.to_vec();
        text.extend(self.about.map_or([0; 32], |id| *id));
        text.extend(self.project.as_bytes());
        format!("{BIND_REF}{}", HEXLOWER.encode(&sha3_256(&text)))
    }
}

impl PadText {
    /// Says inside the text where it belongs, so that nobody can sign its ciphertext as their
    /// own or move it: who reads it finds another writer or project named there.
    pub fn bound(mut self, place: Place<'_>) -> Result<Self, WireError> {
        let taken = self.refs.iter().any(|r| r.starts_with(BIND_REF));
        if taken || self.refs.len() >= pad_limits::REFS {
            return Err(WireError::Length("one reference is for this device's own"));
        }
        self.refs.push(place.reference());
        Ok(self)
    }

    /// The text without that reference; `None` if it belongs elsewhere.
    pub fn unbound(mut self, place: Place<'_>) -> Option<Self> {
        let here = place.reference();
        let elsewhere = |r: &String| r.starts_with(BIND_REF) && *r != here;
        if self.refs.iter().any(elsewhere) {
            return None;
        }
        self.refs.retain(|r| *r != here);
        Some(self)
    }
}

/// A Device to seal to: its CID and its proof-verified ML-KEM encapsulation key.
#[derive(Debug, Clone, Copy)]
pub struct Recipient<'a> {
    pub cid: Cid,
    pub seal_pk: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadOpenError {
    /// This Device is not among the recipients.
    NotForMe,
    /// The wrap opened to a key for another CID.
    WrongAudience,
    Seal(SealError),
    /// The text did not authenticate under the content key.
    OpenFailed,
    Wire(WireError),
}

/// Seals `text` to every recipient. Entropy order: `K`, the text nonce, then each wrap's.
pub fn seal_text(
    text: &PadText,
    to: &[Recipient<'_>],
    entropy: &mut dyn Entropy,
) -> Result<PadSealed, SealError> {
    seal(text, PAD_AAD, to, entropy)
}

/// Opens the text with this Device's key, checking the wrap names this Device's CID.
pub fn open_text(
    sealed: &PadSealed,
    own_cid: Cid,
    key: &KemSecretKey,
) -> Result<PadText, PadOpenError> {
    open(sealed, PAD_AAD, own_cid, key)
}

/// Seals the board `from` writes to `project`.
pub fn seal_work(
    text: &WorkText,
    (project, from): (&str, Cid),
    to: &[Recipient<'_>],
    entropy: &mut dyn Entropy,
) -> Result<PadSealed, SealError> {
    seal(text, &work_aad(project, from), to, entropy)
}

pub fn open_work(
    sealed: &PadSealed,
    (project, from): (&str, Cid),
    own_cid: Cid,
    key: &KemSecretKey,
) -> Result<WorkText, PadOpenError> {
    open(sealed, &work_aad(project, from), own_cid, key)
}

fn seal<T: Wire>(
    text: &T,
    aad: &[u8],
    to: &[Recipient<'_>],
    entropy: &mut dyn Entropy,
) -> Result<PadSealed, SealError> {
    let plaintext = cbor::encode(&text.to_value()).map_err(SealError::Wire)?;
    T::from_value(text.to_value()).map_err(SealError::Wire)?;
    let mut k = Zeroizing::new([0u8; 32]);
    entropy.fill(k.as_mut());
    let mut n = [0u8; AEAD_NONCE_LEN];
    entropy.fill(&mut n);
    let enc = aead_seal(&k, &n, &plaintext, aad).map_err(|_| SealError::Malformed)?;
    let keys = to
        .iter()
        .map(|r| {
            let inner = ContentKey { aud: r.cid, k: *k };
            Ok(KeyWrap {
                cid: r.cid,
                wrap: Sealed::seal(r.seal_pk, &inner, entropy)?,
            })
        })
        .collect::<Result<Vec<_>, SealError>>()?;
    let sealed = PadSealed {
        keys,
        n,
        enc: Bytes(enc),
    };
    PadSealed::from_value(sealed.to_value()).map_err(SealError::Wire)
}

fn open<T: Wire>(
    sealed: &PadSealed,
    aad: &[u8],
    own_cid: Cid,
    key: &KemSecretKey,
) -> Result<T, PadOpenError> {
    let wrap = sealed
        .keys
        .iter()
        .find(|w| w.cid == own_cid)
        .ok_or(PadOpenError::NotForMe)?;
    let ck: ContentKey = wrap.wrap.open(key).map_err(PadOpenError::Seal)?;
    let k = Zeroizing::new(ck.k);
    if ck.aud != own_cid {
        return Err(PadOpenError::WrongAudience);
    }
    let plaintext =
        aead_open(&k, &sealed.n, &sealed.enc.0, aad).map_err(|_| PadOpenError::OpenFailed)?;
    let value = cbor::decode(&plaintext).map_err(PadOpenError::Wire)?;
    T::from_value(value).map_err(PadOpenError::Wire)
}
