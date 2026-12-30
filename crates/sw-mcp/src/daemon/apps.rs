//! This Person's synchronized.work app: a Device of theirs that reads along with their
//! machines' own notes, and whose text is never a hand-off.

use sw_protocol::gate::{BoundDevice, SignedInFor};

use super::Daemon;
use super::devices::name_among;
use crate::pad::state::DeviceKind;

pub(super) fn is_app(d: &BoundDevice) -> bool {
    device_kind(d) == DeviceKind::App
}

pub(super) fn device_kind(d: &BoundDevice) -> DeviceKind {
    match d.signed_in_for {
        SignedInFor::Machine => DeviceKind::Machine,
        SignedInFor::App => DeviceKind::App,
    }
}

/// Says that an app reads along, if one of `mine` is one.
pub(super) fn reads_along(mine: &[BoundDevice]) -> Option<String> {
    let apps: Vec<String> = mine
        .iter()
        .filter(|d| is_app(d))
        .map(|d| name_among(d, mine))
        .collect();
    (!apps.is_empty()).then(|| {
        format!(
            "The synchronized.work app ({}) gets a copy of the notes between your own machines and of their answers.",
            apps.join(", ")
        )
    })
}

impl Daemon {
    pub(super) fn own_apps(&self) -> Vec<BoundDevice> {
        let mine = self.own_roster().iter();
        mine.filter(|d| is_app(d)).cloned().collect()
    }
}
