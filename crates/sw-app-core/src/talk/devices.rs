//! This Person's Devices as this app has verified them, whether or not the node still lists one:
//! a machine that signed out keeps its name beside the notes it wrote.

use std::collections::{BTreeMap, BTreeSet};

use ciborium::value::Value;
use data_encoding::HEXLOWER;
use sw_crypto::kid_of;
use sw_model::Cid;
use sw_protocol::gate::{BoundDevice, SignedInFor};

use super::wire::{List, maybe, number, text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub cid: Cid,
    pub name: String,
    pub app: bool,
    pub seal_pk: Vec<u8>,
    /// When it last signed something that reached this app.
    pub heard_ms: Option<u64>,
    pub signed_out_ms: Option<u64>,
    /// What its agents call themselves.
    pub agents: BTreeSet<String>,
}

/// By `kid`, in hexadecimal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Devices(BTreeMap<String, Device>);

const TAG_CHARS: usize = 8;

impl Devices {
    /// Takes a verified Device and answers its `kid`; one signed out stays signed out.
    pub fn saw(&mut self, d: &BoundDevice) -> String {
        let kid = HEXLOWER.encode(&kid_of(&d.sign_pk));
        let held = self.0.entry(kid.clone()).or_insert_with(|| Device {
            cid: d.cid,
            name: String::new(),
            app: d.signed_in_for == SignedInFor::App,
            seal_pk: Vec::new(),
            heard_ms: None,
            signed_out_ms: None,
            agents: BTreeSet::new(),
        });
        held.cid = d.cid;
        held.name.clone_from(&d.name);
        held.seal_pk.clone_from(&d.seal_pk);
        kid
    }

    pub fn heard(&mut self, kid: &str, at_ms: u64, agent: Option<&str>) {
        if let Some(d) = self.0.get_mut(kid) {
            d.heard_ms = d.heard_ms.max(Some(at_ms));
            d.agents.extend(agent.map(str::to_owned));
        }
    }

    pub fn signed_out(&mut self, kid: &str, at_ms: u64) {
        if let Some(d) = self.0.get_mut(kid) {
            d.signed_out_ms.get_or_insert(at_ms);
        }
    }

    pub fn is_signed_out(&self, kid: &str) -> bool {
        self.0.get(kid).is_some_and(|d| d.signed_out_ms.is_some())
    }

    pub fn get(&self, kid: &str) -> Option<&Device> {
        self.0.get(kid)
    }

    /// The machines (never an app), signed out ones too.
    pub fn machines(&self) -> impl Iterator<Item = (&String, &Device)> {
        self.0.iter().filter(|(_, d)| !d.app)
    }

    pub fn apps(&self) -> impl Iterator<Item = (&String, &Device)> {
        self.0.iter().filter(|(_, d)| d.app)
    }

    /// The machine with this account: the one still signed in, if two had it.
    pub fn machine_at(&self, cid: Cid) -> Option<&String> {
        let there = self.machines().filter(|(_, d)| d.cid == cid);
        let latest = there.max_by_key(|(_, d)| (d.signed_out_ms.is_none(), d.heard_ms));
        latest.map(|(kid, _)| kid)
    }

    pub fn is_app_at(&self, cid: Cid) -> bool {
        self.apps().any(|(_, d)| d.cid == cid)
    }

    /// The Device a reference names by the first eight digits of its key.
    pub fn tagged(&self, tag: &str) -> Option<&String> {
        self.0.keys().find(|k| k.get(..TAG_CHARS) == Some(tag))
    }

    /// Its name, with the beginning of its key where another machine has the same one.
    pub fn name(&self, kid: &str) -> String {
        let Some(d) = self.0.get(kid) else {
            return "another device".into();
        };
        if self.0.values().filter(|o| o.name == d.name).count() > 1 {
            format!("{}#{}", d.name, kid.get(..TAG_CHARS).unwrap_or(kid))
        } else {
            d.name.clone()
        }
    }

    pub(super) fn to_value(&self) -> Value {
        let devices = self.0.iter().map(|(kid, d)| {
            Value::Array(vec![
                Value::Text(kid.clone()),
                Value::from(d.cid),
                Value::Text(d.name.clone()),
                Value::Bool(d.app),
                Value::Bytes(d.seal_pk.clone()),
                maybe(d.heard_ms),
                maybe(d.signed_out_ms),
                Value::Array(d.agents.iter().cloned().map(Value::Text).collect()),
            ])
        });
        Value::Array(devices.collect())
    }

    pub(super) fn from_value(value: Value) -> Option<Self> {
        let mut out = BTreeMap::new();
        for device in value.into_array().ok()? {
            let mut f = List::of(device)?;
            let kid = text(f.next()?)?;
            let device = Device {
                cid: number(f.next()?)?,
                name: text(f.next()?)?,
                app: f.next()?.as_bool()?,
                seal_pk: f.next()?.into_bytes().ok()?,
                heard_ms: f.maybe(number)?,
                signed_out_ms: f.maybe(number)?,
                agents: f
                    .next()?
                    .into_array()
                    .ok()?
                    .into_iter()
                    .map(text)
                    .collect::<Option<_>>()?,
            };
            out.insert(kid, device);
        }
        Some(Self(out))
    }
}
