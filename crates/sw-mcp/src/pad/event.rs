//! The one shape of a scratchpad event, for the channel push and the blocking wait alike; the
//! text around it is in [`super::words`].

use serde::Serialize;

use super::state::{DeviceKind, EventKind, EventRec, PadState, person_of};
use super::words::frame;
use crate::frame::sanitize_bounded;
use crate::hand::news::Told;
use crate::hand::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// The default for every other person: suggestions only.
    Untrusted,
    /// A machine of somebody locally trusted with `sw-mcp pad trust`. Never their app.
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
    /// The agent's own word for itself: only the Device is proven.
    pub calls_itself: Option<String>,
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
    /// For a note: the agents on this Device it is for alone.
    pub to_agents: Vec<String>,
    pub reply: Option<String>,
    pub reason: Option<String>,
    pub at: u64,
    /// What happened to a hand-off; its texts are data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_off: Option<Told>,
    pub frame: String,
}

const TEXT_BYTES: usize = sw_protocol::payload::pad::pad_limits::TEXT_BYTES;

pub(super) fn by_the_node(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::JoinRequested | EventKind::Joined | EventKind::Refused
    )
}

/// The one place that decides it. Only a machine can be trusted, never an app.
fn trust_of(state: &PadState, id_fp: &str, kind: Option<DeviceKind>, own: &str) -> Trust {
    let machine = kind.is_some_and(|k| k != DeviceKind::App);
    if id_fp == own && state.own_handoffs && machine {
        Trust::SelfPerson
    } else if id_fp == own {
        Trust::OwnDevice
    } else if state.trusted.contains_key(id_fp) && machine {
        Trust::Trusted
    } else {
        Trust::Untrusted
    }
}

/// An event of a hand-off, which only this Person's own machines have.
fn render_hand_off(state: &PadState, rec: &EventRec, own: &str) -> Option<PadEvent> {
    let told: Told = serde_json::from_str(rec.detail.as_deref()?).ok()?;
    let device_kind = Some(if told.here {
        DeviceKind::ThisMachine
    } else {
        DeviceKind::Machine
    });
    let trust = trust_of(state, own, device_kind, own);
    let clean = |t: &str| sanitize_bounded(t, TEXT_BYTES);
    Some(PadEvent {
        cursor: rec.cursor,
        kind: rec.kind,
        project: String::new(),
        note_id: rec.note_id.clone(),
        from: Some(Party {
            id_fp: own.to_owned(),
            label: None,
            device: Some(clean(&told.device)),
            device_kind,
            calls_itself: told.agent.as_deref().map(clean),
        }),
        verified: true,
        confirmed_member: None,
        trust,
        body: clean(&told.goal),
        refs: Vec::new(),
        to_agents: rec.about.iter().cloned().collect(),
        reply: None,
        reason: None,
        at: 0,
        frame: words::frame(&told, trust),
        hand_off: Some(told),
    })
}

/// Renders `rec` from the state, or `None` if what it refers to is gone.
pub fn render(state: &PadState, rec: &EventRec, own_id_fp: &str) -> Option<PadEvent> {
    if matches!(rec.kind, EventKind::Offer | EventKind::Handoff) {
        return render_hand_off(state, rec, own_id_fp);
    }
    let clean = |t: &str| sanitize_bounded(t, TEXT_BYTES);
    let party = |id: &str, device: &Option<String>, device_kind, agent: &Option<String>| Party {
        id_fp: id.to_owned(),
        label: state.trusted.get(id).map(|l| clean(l)),
        device: device.as_deref().map(clean),
        device_kind,
        calls_itself: agent.as_deref().map(clean),
    };
    let (project, from, body, refs, reply, at) = match rec.kind {
        EventKind::Note => {
            let n = state.received.get(&rec.note_id)?;
            (
                n.project.clone(),
                Some(party(
                    &n.from.id_fp,
                    &n.from.device,
                    n.from.device_kind,
                    &n.from_agent,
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
                Some(party(person_of(&a.by), &a.device, a.device_kind, &a.agent)),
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
        | EventKind::MembersChanged
        | EventKind::Offer
        | EventKind::Handoff => (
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
    let trust = from.as_ref().map_or(Trust::Untrusted, |p| {
        trust_of(state, &p.id_fp, p.device_kind, own_id_fp)
    });
    let to_agents = note.filter(|_| rec.kind == EventKind::Note);
    let to_agents = to_agents.map(|n| n.for_agents.clone()).unwrap_or_default();
    let mut event = PadEvent {
        cursor: rec.cursor,
        kind: rec.kind,
        project: clean(&project),
        note_id: rec.note_id.clone(),
        from,
        verified: !by_the_node(rec.kind),
        confirmed_member,
        trust,
        body: clean(&body),
        refs: refs.iter().map(|r| clean(r)).collect(),
        to_agents,
        reply: reply.as_deref().map(clean),
        reason: (rec.kind == EventKind::Refused).then(|| rec.detail.clone().unwrap_or_default()),
        at,
        hand_off: None,
        frame: String::new(),
    };
    event.frame = frame(&event);
    Some(event)
}
