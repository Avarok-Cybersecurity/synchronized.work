//! A note for this Person's own Devices: all others, or the ones named, or one agent on one of
//! them (`machine/agent`). Their app reads along: it gets a copy, and nothing waits for it.
//! Each agent gets a note of its own, so that each answers for itself.

use serde_json::{Value, json};
use sw_protocol::agent::{AgentAt, AgentName};
use sw_protocol::gate::BoundDevice;
use sw_protocol::payload::{PadDirectory, PadScope, PadText};

use super::Daemon;
use super::apps::{is_app, reads_along};
use super::devices::{kid, name_among};
use super::pad_seal::Outgoing;
use crate::pad::state::device_party;

/// Whom one note is for: whole Devices, or one agent on one Device.
struct Aim {
    devices: Vec<BoundDevice>,
    agent: Option<AgentName>,
}

impl Daemon {
    pub(super) fn post_own(
        &mut self,
        d: &PadDirectory,
        to: Option<Vec<String>>,
        text: &PadText,
        by: Option<&AgentName>,
    ) -> Result<Value, String> {
        let retention = d.retention_ms.ok_or("no retention for one's own notes")?;
        let mine = self.own_roster().to_vec();
        let aims = self.aims(to, &mine, by)?;
        let one = aims.len() == 1;
        let mut notes = Vec::new();
        for aim in aims {
            let to = aim_name(&aim, &mine);
            match self.note_to(d, aim, text, by, retention) {
                Ok(note) => notes.push(note),
                Err(e) if one => return Err(e),
                Err(e) => notes.push(json!({ "for": to, "error": e })),
            }
        }
        let mut done = match notes.pop() {
            Some(only) if notes.is_empty() => only,
            last => {
                notes.extend(last);
                json!({ "notes": notes })
            }
        };
        if let Some(said) = reads_along(&mine) {
            done["reads_along"] = json!(said);
        }
        Ok(done)
    }

    /// The notes to write: one for the whole Devices, one for each agent. A Device named both
    /// ways is told as a whole, which its agent hears too.
    fn aims(
        &self,
        to: Option<Vec<String>>,
        mine: &[BoundDevice],
        by: Option<&AgentName>,
    ) -> Result<Vec<Aim>, String> {
        let is_this = |b: &BoundDevice| Some(b.cid) == self.cid;
        let mut whole: Vec<BoundDevice> = Vec::new();
        let mut agents: Vec<(BoundDevice, AgentName)> = Vec::new();
        let Some(names) = to else {
            whole.extend(mine.iter().filter(|b| !is_this(b)).cloned());
            if whole.is_empty() {
                return Err(
                    "you are signed in on no other device yet; run the same setup there".into(),
                );
            }
            return Ok(vec![Aim {
                devices: whole,
                agent: None,
            }]);
        };
        for wanted in &names {
            let (device, agent) = match wanted.split_once('/') {
                Some((device, agent)) => (device, Some(agent.parse::<AgentName>()?)),
                None => (wanted.as_str(), None),
            };
            let key = self.device_named(device)?;
            let there = mine.iter().find(|b| kid(b) == key).cloned();
            let there = there.ok_or_else(|| format!("the node does not list {device:?} now"))?;
            match agent {
                None if is_this(&there) => {
                    return Err(format!(
                        "that is this device; an agent on it is {device}/<its name>"
                    ));
                }
                None => {
                    if whole.iter().all(|b| b.cid != there.cid) {
                        whole.push(there);
                    }
                }
                Some(_) if is_app(&there) => {
                    return Err(format!("{device} is the app; no agent runs on it"));
                }
                Some(a) if is_this(&there) && by == Some(&a) => {
                    return Err(format!("{wanted} is you"));
                }
                Some(a) => {
                    if !agents.iter().any(|(b, n)| b.cid == there.cid && *n == a) {
                        agents.push((there, a));
                    }
                }
            }
        }
        agents.retain(|(b, _)| whole.iter().all(|w| w.cid != b.cid));
        let whole = (!whole.is_empty()).then_some(Aim {
            devices: whole,
            agent: None,
        });
        let agents = agents.into_iter().map(|(b, a)| Aim {
            devices: vec![b],
            agent: Some(a),
        });
        Ok(whole.into_iter().chain(agents).collect())
    }

    fn note_to(
        &mut self,
        d: &PadDirectory,
        aim: Aim,
        text: &PadText,
        by: Option<&AgentName>,
        retention: u64,
    ) -> Result<Value, String> {
        let mine = self.own_roster().to_vec();
        let here = aim.devices.iter().any(|b| Some(b.cid) == self.cid);
        let at = |b: &BoundDevice, a: &AgentName| {
            AgentAt::new(&b.name, &sw_crypto::kid_of(&b.sign_pk), a.clone())
        };
        let agents: Vec<AgentAt> = match (&aim.agent, aim.devices.first()) {
            (Some(a), Some(b)) => vec![at(b, a)],
            _ => Vec::new(),
        };
        let (name, to) = (aim_name(&aim, &mine), aim.agent);
        let names: Vec<String> = aim.devices.iter().map(|b| name_among(b, &mine)).collect();
        let owed = aim.devices.iter().filter(|b| !is_app(b));
        let owed = owed
            .map(|b| device_party(b.id_fp.as_str(), b.cid))
            .collect();
        let apps = self.own_apps();
        let mut devices = aim.devices;
        // One that stays here is sealed to the app, or for its id alone.
        if here && !apps.is_empty() {
            devices.clear();
        }
        for app in apps {
            if devices.iter().all(|b| b.cid != app.cid) {
                devices.push(app);
            }
        }
        let note = Outgoing {
            project: d.project.clone(),
            scope: PadScope::All,
            to: Vec::new(),
            devices,
            owed,
            text: text.clone(),
            named: self.naming(text, by, &agents),
            by: by.cloned(),
        };
        let Some(agent) = to else {
            let mut done = self.store_note(note, retention)?;
            done["sealed_to_devices"] = json!(names);
            return Ok(done);
        };
        let mut done = if here {
            self.leave_here(note, &agent, retention)?
        } else {
            self.store_note(note, retention)?
        };
        done["for"] = json!(name);
        done["then"] = json!(if here && self.names_here().contains(agent.as_str()) {
            format!("{agent} runs on this device now and is shown the note.")
        } else {
            format!(
                "Only an agent called {agent} there is shown the note. If none runs now, it waits until one does, at most until expires_at."
            )
        });
        Ok(done)
    }
}

fn aim_name(aim: &Aim, mine: &[BoundDevice]) -> String {
    let names: Vec<String> = aim.devices.iter().map(|b| name_among(b, mine)).collect();
    let names = names.join(", ");
    match &aim.agent {
        Some(a) => format!("{names}/{a}"),
        None => names,
    }
}
