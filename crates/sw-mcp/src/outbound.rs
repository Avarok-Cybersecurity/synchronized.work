//! This Device's messages ([`sw_device::outbound`]), and the name of this build.

pub use sw_device::outbound::*;

/// `HELLO.client_build`.
pub const CLIENT_BUILD: &str = concat!("sw-mcp/", env!("CARGO_PKG_VERSION"));
