//! The node's test rules, and what a test reads back from what it sent.

use sw_crypto::SigningKey;
use sw_model::{Approval, Cid, PersonPolicy};
use sw_node::core::Rules;
use sw_node::limits::Limits;
use sw_protocol::payload::Payload;
use sw_protocol::signed::SwMessage;

/// Test limits: small enough that a test can reach each one.
pub fn rules(issuer: &SigningKey) -> Rules {
    Rules {
        sign_in_issuer: issuer.public_key().to_vec(),
        limits: Limits {
            inbox_max_signals: 4,
            inbox_max_bytes: 64 * 1024,
            max_persons: 8,
            max_tasks: 16,
            tasks_per_person: 12,
            pad_rate_per_min: 10,
            pad_pending_max: 50,
            pad_pending_per_writer: 20,
            work_rate_per_min: 30,
            pad_bytes_per_person: 4 * 1024 * 1024,
            pad_bytes_total: 40 << 20,
            progress_rate_per_min: 4,
            subscriptions_per_session: 2,
            subscribers_per_project: 3,
            link_redeem_per_min: 3,
            link_redeem_node_per_min: 5,
            // The contract's one second: the tests that reach it step the clock past it.
            identity_challenge_interval_ms: 1000,
        },
        new_person_policy: PersonPolicy {
            approval: Approval::Manual,
            rate_per_min: 10,
        },
        server_identity: None,
    }
}

/// The `NOTIFY` kinds in what the node sent, per recipient CID.
pub fn notified(sent: &[(Cid, Vec<u8>)]) -> Vec<(Cid, String)> {
    sent.iter()
        .filter_map(|(to, bytes)| match SwMessage::from_bytes(bytes).ok()? {
            SwMessage::Unsigned(Payload::Notify(n)) => Some((*to, n.kind)),
            _ => None,
        })
        .collect()
}
