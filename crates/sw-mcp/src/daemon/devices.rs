//! Who is in each project, Device by Device: every proof the node lists is verified against
//! the pinned issuer here, and a Device this Person signed out is never listed again. A
//! Device newly added to this Person's own account wakes their agents.

use std::collections::{BTreeMap, BTreeSet};

use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use serde_json::{Value, json};
use sw_crypto::kid_of;
use sw_protocol::gate::{BoundDevice, verify_proof};
use sw_protocol::payload::PadDirectory;
use sw_protocol::payload::pad::pad_limits;

use super::apps::{device_kind, is_app, reads_along};
use super::{Daemon, now_ms};
use crate::VERSION;
use crate::adapters::CitadelIdentity;
use crate::pad::state::{EventKind, OwnDevice};

/// A Device's key tag, as `keys::DeviceKeys::tag` gives this one's.
pub(super) fn tag(d: &BoundDevice) -> String {
    HEXLOWER.encode(&kid_of(&d.sign_pk)[..4])
}

pub(super) fn kid(d: &BoundDevice) -> String {
    HEXLOWER.encode(&kid_of(&d.sign_pk))
}

/// `d`'s name, with its key tag where another Device of the same Person has that name too.
pub(super) fn name_among(d: &BoundDevice, all: &[BoundDevice]) -> String {
    let same = |o: &&BoundDevice| o.id_fp == d.id_fp && o.name == d.name;
    if all.iter().filter(same).count() > 1 {
        format!("{}#{}", d.name, tag(d))
    } else {
        d.name.clone()
    }
}

/// `kid`'s name without the key tag [`name_among`] may have given it.
fn bare(name: &str, kid: &str) -> String {
    let tag = kid.get(..8).unwrap_or_default();
    name.strip_suffix(&format!("#{tag}"))
        .unwrap_or(name)
        .to_owned()
}

impl Daemon {
    /// Every Device of this Person's this one ever saw and nobody signed out: `kid` to name.
    /// The node cannot hide a stolen one from its owner by leaving it out.
    pub(super) fn known_devices(&self) -> BTreeMap<String, String> {
        let seen = self.pad.devices.iter().flatten();
        let mut out: BTreeMap<String, String> =
            seen.map(|(k, n)| (k.clone(), bare(&n.name, k))).collect();
        out.extend(self.own_roster().iter().map(|d| (kid(d), d.name.clone())));
        out.retain(|k, _| !self.pad.signed_out.contains_key(k));
        out
    }

    pub(super) fn known_name(&self, kid: &str) -> String {
        let seen = self.pad.devices.as_ref().and_then(|d| d.get(kid));
        seen.map_or_else(|| kid[..8].to_owned(), |d| d.name.clone())
    }

    /// The `kid` of the one Device `wanted` names: its whole key, else a name or `name#tag`.
    pub(super) fn device_named(&self, wanted: &str) -> Result<String, String> {
        let all = self.known_devices();
        // One signed out before can be signed out again: its first order may not hold everywhere.
        if all.contains_key(wanted) || self.pad.signed_out.contains_key(wanted) {
            return Ok(wanted.to_owned());
        }
        let full = |k: &str, n: &str| format!("{n}#{}", &k[..8]);
        let named: Vec<(&String, &String)> = all
            .iter()
            .filter(|(k, n)| *n == wanted || full(k, n) == wanted)
            .collect();
        match named.as_slice() {
            [(kid, _)] => Ok((*kid).clone()),
            [] => Err(format!("no device of yours is called {wanted:?}")),
            many => Err(format!(
                "{wanted:?} names {} devices; say which key: {}",
                many.len(),
                many.iter()
                    .map(|(k, n)| format!("{} is {k}", full(k, n)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    /// Signed out by its own Person, which this Device checked for itself.
    pub(super) fn is_signed_out(&self, d: &BoundDevice) -> bool {
        self.is_gone(d.id_fp.as_str(), &kid(d))
    }

    /// Another key at this Device's own account. The user hears of it as of any new Device and
    /// can sign it out; it is never sealed to.
    pub(super) fn is_impostor(&self, d: &BoundDevice) -> bool {
        Some(d.cid) == self.cid && kid(d) != self.own_kid()
    }

    /// Each member's display name and verified Devices.
    pub(super) fn verified_devices(
        &self,
        d: &PadDirectory,
        issuer: &[u8],
    ) -> BTreeMap<String, (String, Vec<BoundDevice>)> {
        let mut out = BTreeMap::new();
        for m in d.members.iter().flatten() {
            let mut seen = BTreeSet::new();
            let devices = m
                .proofs
                .iter()
                .filter_map(|p| match verify_proof(&p.0, issuer, &CitadelIdentity) {
                    Ok(b) if b.id_fp == m.id_fp => Some(b),
                    other => {
                        log::warn!("dropped a device proof of {}: {other:?}", m.id_fp.as_str());
                        None
                    }
                })
                .filter(|b| !self.is_signed_out(b))
                .filter(|b| seen.insert(kid(b)))
                .collect();
            out.insert(m.id_fp.as_str().to_owned(), (m.display.clone(), devices));
        }
        out
    }

    /// Takes a project's current Devices, forgets the work of those that left, and announces
    /// a new Device of this Person's own.
    pub(super) fn on_roster(&mut self, project: &str, mut devices: Vec<BoundDevice>) {
        let cids: BTreeSet<_> = devices.iter().map(|d| d.cid).collect();
        self.work.state.keep_devices(project, &cids);
        if project == self.own_project() {
            self.own_devices(&devices);
        }
        devices.retain(|d| !self.is_impostor(d));
        self.roster.insert(project.to_owned(), devices);
    }

    fn own_devices(&mut self, devices: &[BoundDevice]) {
        let when = self.known_since();
        // The node lists the newest Devices only: one it left out is still known.
        for d in devices {
            self.know_device(d, &name_among(d, devices), when);
        }
        self.save_pad();
        self.wake_pad();
    }

    /// What was there first is said too: a Device nobody expected may be among it. This
    /// Device is in the list from the first directory on.
    fn known_since(&self) -> &'static str {
        let listed = self.pad.devices.as_ref();
        if listed.is_some_and(|d| d.contains_key(&self.own_kid())) {
            ""
        } else {
            " · already on this account when this device joined"
        }
    }

    /// A Device of this Person's that signed something, whether or not the node lists it.
    pub(super) fn saw_device(&mut self, d: &BoundDevice) {
        let id = kid(d);
        if id != self.own_kid() && !self.known_devices().contains_key(&id) {
            self.know_device(d, &d.name, self.known_since());
            self.save_pad();
            self.wake_pad();
        }
    }

    fn know_device(&mut self, d: &BoundDevice, name: &str, when: &str) {
        let id = kid(d);
        let device = OwnDevice {
            name: name.to_owned(),
            proof: BASE64URL_NOPAD.encode(&d.proof),
        };
        let known = self.pad.devices.get_or_insert_default();
        let new = known.insert(id.clone(), device).is_none();
        if !new || id == self.own_kid() {
            return;
        }
        let words = crate::trust::fingerprint_words(&kid_of(&d.sign_pk));
        log::warn!("a device was added to this account: {name} ({words})");
        let what = if is_app(d) {
            " · the synchronized.work app"
        } else {
            ""
        };
        let text = format!("{name}{what} · fingerprint: {words}{when}");
        let exp = now_ms() + pad_limits::LIFETIME_MS;
        let key = format!("device/{id}");
        self.pad
            .notice_in(EventKind::DeviceAdded, &key, name, &text, exp);
    }

    pub(super) fn own_roster(&self) -> &[BoundDevice] {
        self.roster
            .get(&self.own_project())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(super) fn device_list(&self) -> Value {
        let (all, own) = (self.own_roster(), self.own_kid());
        let known = self.known_devices();
        let words = |k: &str| {
            let bytes = HEXLOWER.decode(k.as_bytes()).ok();
            let kid = bytes.and_then(|b| <sw_crypto::Kid>::try_from(b).ok());
            kid.map(|k| crate::trust::fingerprint_words(&k))
        };
        let devices: Vec<Value> = known
            .iter()
            .map(|(key, name)| {
                let listed = all.iter().find(|d| kid(d) == *key);
                json!({ "name": listed.map_or_else(|| name.clone(), |d| name_among(d, all)),
                    "tag": &key[..8], "key": key, "device_cid": listed.map(|d| d.cid),
                    "kind": listed.map(device_kind), "listed_by_the_node": listed.is_some(), "this_device": *key == own,
                    "fingerprint": words(key) })
            })
            .collect();
        let mut list = json!({
            "id_fp": self.own_id(), "online": self.online, "devices": devices, "agents_here": self.names_here(), "version": VERSION
        });
        if let Some(said) = reads_along(all) {
            list["reads_along"] = json!(said);
        }
        list
    }
}
