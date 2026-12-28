//! Scratchpad records made by hand, for tests of the state alone.
#![allow(dead_code)]

use std::collections::BTreeSet;

use sw_mcp::pad::state::*;
use sw_mcp::pad::wake::Waiting;

pub const NOW: u64 = 1_795_000_000_000;
pub const LIMITS: PadLimits = PadLimits {
    per_sender_per_min: 10,
    pending_max: 50,
};

/// The next event for whoever waits.
pub fn next(s: &mut PadState, after: u64) -> Option<EventRec> {
    s.next_for(after, Waiting::default(), &BTreeSet::new())
}

pub fn note(from: &str, body: &str, at: u64) -> Received {
    Received {
        project: "p".into(),
        from: Sender {
            id_fp: from.into(),
            kid: None,
            device_cid: 7,
            device: None,
            device_kind: Some(DeviceKind::Machine),
            seal_pk: String::new(),
        },
        body: body.into(),
        refs: vec!["https://github.com/o/r/pull/9".into()],
        at,
        exp: at + 3_600_000,
        received_at: at,
        acked: false,
        confirmed: true,
        for_agents: vec![],
        from_agent: None,
        answered_by: None,
    }
}

pub fn sent(to: &[&str]) -> Sent {
    Sent {
        project: "p".into(),
        to: to.iter().map(|s| (*s).to_owned()).collect(),
        body: "free to merge".into(),
        refs: vec![],
        at: NOW,
        exp: NOW + 3_600_000,
        acks: vec![],
        agent: None,
        stored: None,
    }
}

pub fn ack(by: &str) -> AckRec {
    AckRec {
        by: by.into(),
        device: None,
        device_kind: None,
        agent: None,
        at: NOW,
        reply: Some("merging now".into()),
    }
}
