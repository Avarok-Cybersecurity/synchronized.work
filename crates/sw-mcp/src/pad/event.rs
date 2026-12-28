//! The one shape of a scratchpad event, for the channel push and the blocking wait alike; the
//! text around it is in [`super::words`].

use serde::Serialize;

use super::state::{DeviceKind, EventKind, EventRec, PadState, person_of};
use super::words::frame;
use crate::frame::sanitize_bounded;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// The default for every other person: suggestions only.
    Untrusted,
    /// Locally trusted with `sw-mcp pad trust add`.
    Trusted,
    /// Another Device of this Device's own Person: data, like anyone's.
    OwnDevice,
    /// A machine of this Person's, once this Device's user allowed it with `sw-mcp pad
    /// trust-own-devices`. Never their app.
    #[serde(rename = "self")]
    SelfPerson,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Party {
    pub id_fp: String,
    /// The local trust label, if this Device's user gave one.
    pub label: Option<String>,
    /// The sending Device's own name, as the issuer signed it.
    pub device: Option<String>,
    /// Absent where it is not known.
    pub device_kind: Option<DeviceKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PadEvent {
    pub cursor: u64,
    pub kind: EventKind,
    pub project: String,
    pub note_id: String,
    /// The note's author (`note`) or the acker (`ack`); absent for `refused`.
    pub from: Option<Party>,
    /// A signature was checked. Join events and refusals are the node's own word instead.
    pub verified: bool,
    /// For a note: whether the project's owner let its sender in, by a signature checked here.
    pub confirmed_member: Option<bool>,
    pub trust: Trust,
    pub body: String,
    pub refs: Vec<String>,
    pub reply: Option<String>,
    pub reason: Option<String>,
    pub at: u64,
    pub frame: String,
}

const TEXT_BYTES: usize = sw_protocol::payload::pad::pad_limits::TEXT_BYTES;

pub(super) fn by_the_node(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::JoinRequested | EventKind::Joined | EventKind::Refused
    )
}

fn trust_of(state: &PadState, id_fp: &str, kind: Option<DeviceKind>, own: &str) -> Trust {
    if id_fp == own && state.own_handoffs && kind == Some(DeviceKind::Machine) {
        Trust::SelfPerson
    } else if id_fp == own {
        Trust::OwnDevice
    } else if state.trusted.contains_key(id_fp) {
        Trust::Trusted
    } else {
        Trust::Untrusted
    }
}

/// Renders `rec` from the state, or `None` if what it refers to is gone.
pub fn render(state: &PadState, rec: &EventRec, own_id_fp: &str) -> Option<PadEvent> {
    let clean = |t: &str| sanitize_bounded(t, TEXT_BYTES);
    let (project, from, body, refs, reply, at) = match rec.kind {
        EventKind::Note => {
            let n = state.received.get(&rec.note_id)?;
            (
                n.project.clone(),
                Some((
                    n.from.id_fp.clone(),
                    n.from.device.clone(),
                    n.from.device_kind,
                )),
                n.body.clone(),
                n.refs.clone(),
                None,
                n.at,
            )
        }
        EventKind::Ack => {
            let s = state.sent.get(&rec.note_id)?;
            let a = s.acks.iter().find(|a| Some(&a.by) == rec.detail.as_ref())?;
            (
                s.project.clone(),
                Some((
                    person_of(&a.by).to_owned(),
                    a.device.clone(),
                    // An app acknowledges nothing.
                    Some(DeviceKind::Machine),
                )),
                s.body.clone(),
                s.refs.clone(),
                a.reply.clone(),
                a.at,
            )
        }
        EventKind::JoinRequested
        | EventKind::Joined
        | EventKind::Overlap
        | EventKind::DeviceAdded
        | EventKind::DeviceSignedOut
        | EventKind::MembersChanged => (
            rec.subject.clone().unwrap_or_default(),
            None,
            rec.detail.clone().unwrap_or_default(),
            vec![],
            None,
            0,
        ),
        EventKind::Refused => {
            let sent = state
                .sent
                .get(&rec.note_id)
                .map(|s| (&s.project, &s.body, s.at));
            let acked = state
                .received
                .get(&rec.note_id)
                .map(|n| (&n.project, &n.body, n.at));
            let (project, body, at) = sent.or(acked)?;
            (project.clone(), None, body.clone(), vec![], None, at)
        }
    };
    let note = state.received.get(&rec.note_id);
    let confirmed_member = note
        .filter(|_| rec.kind == EventKind::Note)
        .map(|n| n.confirmed);
    let trust = from.as_ref().map_or(Trust::Untrusted, |(f, _, kind)| {
        trust_of(state, f, *kind, own_id_fp)
    });
    let party = from.map(|(id_fp, device, device_kind)| Party {
        device_kind,
        label: state.trusted.get(&id_fp).map(|l| clean(l)),
        device: device.map(|d| clean(&d)),
        id_fp,
    });
    let mut event = PadEvent {
        cursor: rec.cursor,
        kind: rec.kind,
        project: clean(&project),
        note_id: rec.note_id.clone(),
        from: party,
        verified: !by_the_node(rec.kind),
        confirmed_member,
        trust,
        body: clean(&body),
        refs: refs.iter().map(|r| clean(r)).collect(),
        reply: reply.as_deref().map(clean),
        reason: (rec.kind == EventKind::Refused).then(|| rec.detail.clone().unwrap_or_default()),
        at,
        frame: String::new(),
    };
    event.frame = frame(&event);
    Some(event)
}
