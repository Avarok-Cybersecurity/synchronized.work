//! Why a sign-in failed, in words a person can act on.

use citadel_io::{ErrorCode, NetworkError};
use citadel_sdk::prelude::OLDEST_PEER_PROTOCOL_VERSION;

/// What the published installer is run with; it replaces an installed `sw-mcp` in place.
pub const UPDATE_LINE: &str = "curl -fsSL https://synchronized.work/install.sh | sh";

/// The two ends' Citadel protocol versions are too far apart to talk, or `error` as it is.
///
/// Either end refuses with the same sentence, which ends in the oldest version the refusing end
/// takes part with. This build's own oldest means it refused the node; any other, that the node
/// refused this build.
pub fn words(error: &NetworkError) -> String {
    if error.code() != ErrorCode::ProtocolVersionUnsupported {
        return format!("login failed: {error}");
    }
    let (major, minor, patch) = OLDEST_PEER_PROTOCOL_VERSION;
    let ours = format!("only with {major}.{minor}.{patch} ");
    if error.to_string().contains(&ours) {
        "synchronized.work runs an older version than this sw-mcp can talk to. It has to be \
         updated; there is nothing to do on this machine, which keeps trying"
            .into()
    } else {
        format!(
            "this sw-mcp is too old for synchronized.work. Update it on this machine: {UPDATE_LINE}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use citadel_io::error;

    fn refusal(theirs: &str, oldest: String) -> NetworkError {
        error!(
            ErrorCode::ProtocolVersionUnsupported,
            theirs.to_owned(),
            oldest
        )
    }

    #[test]
    fn an_older_node_is_said_to_need_the_update() {
        let (major, minor, patch) = OLDEST_PEER_PROTOCOL_VERSION;
        let said = words(&refusal("0.12.4", format!("{major}.{minor}.{patch}")));
        assert!(said.starts_with("synchronized.work runs an older version"));
        assert!(!said.contains(UPDATE_LINE));
    }

    #[test]
    fn a_newer_nodes_refusal_names_the_line_to_run() {
        let (major, minor, patch) = OLDEST_PEER_PROTOCOL_VERSION;
        let newer = format!("{major}.{minor}.{}", u16::from(patch) + 1);
        let said = words(&refusal("0.12.20", newer));
        assert!(said.contains(UPDATE_LINE), "{said}");
    }

    #[test]
    fn any_other_failure_keeps_its_own_words() {
        let said = words(&NetworkError::generic("the password is wrong".to_owned()));
        assert_eq!(said, "login failed: the password is wrong");
    }
}
