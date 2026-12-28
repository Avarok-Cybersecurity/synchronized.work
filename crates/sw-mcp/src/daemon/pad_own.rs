//! A note for this Person's own other Devices: all of them, or the ones named. Their app reads
//! along: it gets a copy, and nothing waits for it.

use serde_json::json;
use sw_protocol::gate::BoundDevice;
use sw_protocol::payload::{PadDirectory, PadScope, PadText};

use super::Daemon;
use super::apps::{is_app, reads_along};
use super::devices::{kid, name_among};
use crate::pad::state::device_party;

impl Daemon {
    pub(super) fn post_own(
        &mut self,
        d: &PadDirectory,
        to: Option<Vec<String>>,
        text: PadText,
    ) -> Result<serde_json::Value, String> {
        let retention = d.retention_ms.ok_or("no retention for one's own notes")?;
        let mine = self.own_roster().to_vec();
        let mut devices: Vec<BoundDevice> = match &to {
            None => mine
                .iter()
                .filter(|b| Some(b.cid) != self.cid)
                .cloned()
                .collect(),
            Some(names) => names
                .iter()
                .map(|n| {
                    let wanted = self.device_named(n)?;
                    let there = mine.iter().find(|b| kid(b) == wanted).cloned();
                    there.ok_or_else(|| format!("the node does not list {n:?} now"))
                })
                .collect::<Result<_, _>>()?,
        };
        if devices.is_empty() {
            return Err(
                "you are signed in on no other device yet; run the same setup there".into(),
            );
        }
        if devices.iter().any(|b| Some(b.cid) == self.cid) {
            return Err("that is this device".into());
        }
        let owed = devices
            .iter()
            .filter(|b| !is_app(b))
            .map(|b| device_party(b.id_fp.as_str(), b.cid))
            .collect();
        let names: Vec<String> = devices.iter().map(|b| name_among(b, &mine)).collect();
        for app in self.own_apps() {
            if devices.iter().all(|b| b.cid != app.cid) {
                devices.push(app);
            }
        }
        let scope = (PadScope::All, Vec::new());
        let mut done = self.store_note(d, scope, &devices, owed, text, json!(names), retention)?;
        if let Some(said) = reads_along(&mine) {
            done["reads_along"] = json!(said);
        }
        Ok(done)
    }
}
