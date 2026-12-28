//! What the conversation needs of the computer it runs on: the time and randomness.

use sw_crypto::Entropy;
use zeroize::Zeroizing;

/// One reading of the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Milliseconds since 1970.
    pub ms: u64,
    /// How far local time is ahead of UTC, in minutes.
    pub offset_min: i32,
}

pub trait System: std::fmt::Debug {
    fn now(&mut self) -> Result<Now, String>;
    /// `len` bytes from a cryptographic generator, at most [`DRAW_BYTES`] at once.
    fn random(&mut self, len: usize) -> Result<Vec<u8>, String>;
}

/// Drawn for one operation. The largest, a note sealed to every Device it may have, takes 32
/// bytes for its key, 12 for a nonce, 16 for the envelope's and 44 for each of 48 wraps.
pub const DRAW_BYTES: usize = 4096;

/// Randomness drawn beforehand, so that a refused draw stops an operation before it begins.
#[derive(Debug)]
pub struct Drawn {
    bytes: Zeroizing<Vec<u8>>,
    used: usize,
}

impl Drawn {
    pub fn draw(system: &mut dyn System) -> Result<Self, String> {
        let bytes = Zeroizing::new(system.random(DRAW_BYTES)?);
        if bytes.len() == DRAW_BYTES {
            Ok(Self { bytes, used: 0 })
        } else {
            Err("fewer random bytes than asked for".into())
        }
    }

    pub fn array<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0; N];
        self.fill(&mut out);
        out
    }
}

impl Entropy for Drawn {
    /// Never hands out a byte twice: with too few left it stops the module, as a system's
    /// generator that fails stops its process.
    #[allow(clippy::expect_used)]
    fn fill(&mut self, out: &mut [u8]) {
        let end = self.used + out.len();
        let from = self.bytes.get(self.used..end);
        out.copy_from_slice(from.expect("one operation takes less than DRAW_BYTES"));
        self.used = end;
    }
}
