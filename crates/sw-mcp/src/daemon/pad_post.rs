//! Completing a post: the node's directory answers, every member's Device proofs are verified
//! against the pinned issuer, and the note is sealed to the targets' verified Devices only.

use std::collections::BTreeMap;

use serde_json::json;
use sw_protocol::agent::AgentName;
use sw_protocol::gate::BoundDevice;
use sw_protocol::payload::{PadDirectory, PadScope, PadText};

use super::Daemon;
use super::devices::name_among;
use super::pad::{AskKind, PadAsk};
use super::pad_seal::Outgoing;
use crate::home::read_private;
use crate::ipc::Reply;

/// A project's people: `id_fp` → display name and verified Devices.
type Listed = BTreeMap<String, (String, Vec<BoundDevice>)>;

/// What the member list does not promise, told with it.
const LIMITS: [&str; 3] = [
    "The node can hold back a removal or a sign-out, never undo one this device has heard of. signed_at is when each of the owner's devices signed the newest list held here; if it matters, compare the six words of compare_with_others with the others' machines.",
    "A member can repeat what a note says as their own words, and can pass on whole a note that names no writer (0.3.0 always names one): a signature shows who sent it, not who first wrote it.",
    "A note that was already waiting at the node when its reader was removed still reaches them.",
];

impl Daemon {
    /// This Device's ENROL, which proves its keys to every reader.
    pub(super) fn own_proof(&self) -> Result<Vec<u8>, String> {
        read_private(&self.home.enrol_proof())
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "this device has not enrolled yet".into())
    }

    pub(super) fn on_pad_directory(&mut self, d: PadDirectory) {
        let Some(issuer) = self.signed_in.as_ref().map(|s| s.issuer_pk.clone()) else {
            return;
        };
        self.keep_enrolment(&d, &issuer);
        let listed = self.verified_devices(&d, &issuer);
        // The node says who is there; who is trusted, it does not decide.
        let trusted = self.trusted(&d.project);
        let (mut members, others): (Listed, Listed) =
            listed.into_iter().partition(|(id, _)| trusted.contains(id));
        let roster = members
            .values()
            .flat_map(|(_, devs)| devs.clone())
            .collect();
        self.on_roster(&d.project, roster);
        for (_, devices) in members.values_mut() {
            devices.retain(|b| !self.is_impostor(b));
        }
        self.tell_joined(&d.project);
        let names = others.keys().cloned().collect();
        self.membership.unconfirmed.insert(d.project.clone(), names);
        self.listed_now(&d.project);
        let (mine, rest): (Vec<PadAsk>, Vec<PadAsk>) = std::mem::take(&mut self.pad_asks)
            .into_iter()
            .partition(|a| a.project == d.project);
        self.pad_asks = rest;
        for ask in mine {
            let answer = match ask.kind {
                AskKind::Members => Ok(
                    json!({ "project": d.project, "retention_ms": d.retention_ms,
                        "signed_at": self.signed_at(&d.project), "compare_with_others": self.words_to_compare(&d.project), "limits": LIMITS, "members": members.iter().chain(&others).map(|(id, (display, devs))| json!({
                    "id_fp": id, "display_as_the_node_reports": display, "confirmed_by_the_owner": trusted.contains(id), "verified_devices": devs.len(),
                    "device_names": devs.iter().map(|b| name_among(b, devs)).collect::<Vec<_>>(),
                    "fingerprint": crate::trust::fingerprint_words(&sw_crypto::sha3_256(id.as_bytes())),
                })).collect::<Vec<_>>() }),
                ),
                AskKind::Post { to, text, by } if d.project == self.own_project() => {
                    self.post_own(&d, to, &text, by.as_ref())
                }
                AskKind::Post { to, text, by } => {
                    self.post(&d, &members, others.is_empty(), to, (text, by))
                }
            };
            let _ = ask.reply.send(match answer {
                Ok(v) => Reply::Ok(v),
                Err(e) => Reply::Error(e),
            });
        }
    }

    fn post(
        &mut self,
        d: &PadDirectory,
        members: &Listed,
        everyone: bool,
        to: Option<Vec<String>>,
        (text, by): (PadText, Option<AgentName>),
    ) -> Result<serde_json::Value, String> {
        let me = self
            .signed_in
            .as_ref()
            .map(|s| s.id_fp.as_str().to_owned())
            .ok_or("not signed in")?;
        let retention = d
            .retention_ms
            .ok_or("the project owner has not set the scratchpad policy")?;
        let targets: Vec<String> = match &to {
            // Whoever has signed out every Device keeps nobody else from the note.
            None => members
                .iter()
                .filter(|(id, (_, devs))| **id != me && !devs.is_empty())
                .map(|(id, _)| id.clone())
                .collect(),
            Some(names) => names
                .iter()
                .map(|n| {
                    let id = self.member_named(n, members);
                    id.ok_or_else(|| format!("{n:?} is not a confirmed member of {}; use an id_fp or your own label for them", d.project))
                })
                .collect::<Result<_, _>>()?,
        };
        if targets.is_empty() || targets.contains(&me) {
            return Err("a note needs at least one other confirmed member".into());
        }
        let without: Vec<&String> = members
            .iter()
            .filter(|(id, (_, devs))| to.is_none() && **id != me && devs.is_empty())
            .map(|(id, _)| id)
            .collect();
        let everyone = everyone && without.is_empty();
        let without = json!(without);
        let mut devices = Vec::new();
        for t in &targets {
            let theirs = &members[t].1;
            if theirs.is_empty() {
                return Err(format!("{t} has no Device with a verified proof yet"));
            }
            devices.extend(theirs.iter().cloned());
        }
        let (scope, listed) = match to {
            None if everyone => (PadScope::All, Vec::new()),
            // Someone the node lists is left out, so the node is told whom the note is for.
            _ => (
                PadScope::Members,
                targets
                    .iter()
                    .map(|t| sw_model::IdFp::parse(t))
                    .collect::<Result<_, _>>()
                    .map_err(|e| format!("{e:?}"))?,
            ),
        };
        let sealed_to: BTreeMap<&String, usize> =
            targets.iter().map(|t| (t, members[t].1.len())).collect();
        let sealed_to = json!(sealed_to);
        let note = Outgoing {
            project: d.project.clone(),
            scope,
            to: listed,
            devices,
            owed: targets.clone(),
            named: self.naming(&text, by.as_ref(), &[]),
            text,
            by,
        };
        let mut done = self.store_note(note, retention)?;
        done["sealed_to_devices"] = sealed_to;
        done["without_a_device"] = without;
        Ok(done)
    }

    /// The member `wanted` names: by id, or by the label this Device's user gave them. The names
    /// the node reports are its own word and choose nobody.
    fn member_named(&self, wanted: &str, members: &Listed) -> Option<String> {
        if members.contains_key(wanted) {
            return Some(wanted.to_owned());
        }
        let labels = self.pad.trusted.iter();
        let mut named = labels.filter(|(id, l)| *l == wanted && members.contains_key(*id));
        match (named.next(), named.next()) {
            (Some((id, _)), None) => Some(id.clone()),
            _ => None,
        }
    }
}
