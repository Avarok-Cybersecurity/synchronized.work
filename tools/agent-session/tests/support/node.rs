//! The node under test, as its own process: `sw-devnode serve`, which runs the node's production
//! set-up on loopback with published test keys.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

use citadel_identity::{ServerKey, fingerprint};

use super::Failure;

/// The node's domain, and the published test seed `sw-devnode` signs with unless told otherwise.
pub const DOMAIN: &str = "synchronized.work";
const SEED: [u8; 32] = [0x11; 32];

pub struct Node {
    process: Child,
    pub tcp_port: u16,
}

impl Node {
    /// Starts the binary `SW_DEVNODE` names and waits until it says it is ready.
    pub fn start(tcp_port: u16) -> Result<Self, Failure> {
        let binary = std::env::var("SW_DEVNODE")
            .map_err(|_| "SW_DEVNODE must name the sw-devnode binary to test")?;
        let mut process = Command::new(binary)
            .args(["serve", "0", "--tcp-port", &tcp_port.to_string()])
            .stdout(Stdio::piped())
            .spawn()?;
        let said = process.stdout.take().ok_or("sw-devnode has no stdout")?;
        let node = Self { process, tcp_port };
        for line in BufReader::new(said).lines() {
            if line?.starts_with("ready ") {
                return Ok(node);
            }
        }
        Err("sw-devnode ended before it was ready".into())
    }

    pub fn fingerprint() -> String {
        fingerprint(ServerKey::from_seed(&SEED).public_key())
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
