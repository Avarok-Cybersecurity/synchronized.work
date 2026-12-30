//! The native adapters for the pure crates' ports: the OS CSPRNG (`Entropy`) and the wall clock
//! (`Clock`).

pub use sw_device::CitadelIdentity;
use sw_protocol::ports::Clock;

/// The operating system's CSPRNG. `getrandom` failing means the OS cannot supply secure
/// randomness; nothing here may continue without it, so the process stops.
#[derive(Debug, Clone, Copy)]
pub struct OsEntropy;

impl sw_crypto::Entropy for OsEntropy {
    fn fill(&mut self, out: &mut [u8]) {
        if let Err(e) = getrandom::fill(out) {
            eprintln!("sw-mcp: the OS random source failed ({e}); stopping");
            std::process::abort();
        }
    }
}

impl OsEntropy {
    pub fn array<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0u8; N];
        sw_crypto::Entropy::fill(self, &mut out);
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    }
}
