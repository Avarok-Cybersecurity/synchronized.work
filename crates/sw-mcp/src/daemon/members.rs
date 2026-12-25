//! Who is in a project, as far as this Device can prove it: what the owner's Devices signed (27)
//! and, on a member's other Devices, whom the invite named as the owner (28). The node's
//! directory is only ever read through these, so it cannot add a reader of its own.

use std::collections::{BTreeMap, BTreeSet};

use data_encoding::HEXLOWER;
use sw_crypto::kid_of;
use sw_model::IdFp;
use sw_model::space::owner_of;
use sw_protocol::gate::BoundDevice;
use sw_protocol::payload::{Joined, PadDirectory, Payload};
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;

use super::Daemon;
use super::onboard::words;
use crate::projects::Role;

/// A join request as the user was shown it, so that an answer is for the person compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    /// The project it joins; absent for a Task in one, or somebody else's project.
    pub(super) project: Option<String>,
    pub(super) person: String,
    /// The node showed this request as somebody else's too.
    pub(super) disputed: bool,
}

/// What this run learned about its projects' members.
#[derive(Debug, Default)]
pub(crate) struct Membership {
    /// Projects whose owner this Person's other Devices were told of.
    pub(super) joined_told: BTreeSet<String>,
    pub(super) shown: BTreeMap<String, Shown>,
    /// People the node lists in a project whom nothing the owner signed names.
    pub(super) unconfirmed: BTreeMap<String, BTreeSet<String>>,
    /// When what was decided here was last sent to the node.
    pub(super) decided_ms: u64,
}

pub(super) fn person(text: &str) -> Result<IdFp, String> {
    IdFp::parse(text).map_err(|_| format!("{text:?} is not a person's id (scratchpad_members)"))
}

impl Daemon {
    pub(super) fn own_kid(&self) -> String {
        HEXLOWER.encode(&kid_of(self.keys.sign.public_key()))
    }

    /// Whether the Person `id_fp` signed their Device `kid` out, which was checked here.
    pub(super) fn is_gone(&self, id_fp: &str, kid: &str) -> bool {
        self.pad.is_gone(&self.own_id(), id_fp, kid)
    }

    /// Whom this Device seals `project`'s text to, whatever the node lists.
    pub(super) fn trusted(&self, project: &str) -> BTreeSet<String> {
        let me = self.own_id();
        if let Some(person) = owner_of(project) {
            return (person.as_str() == me).then_some(me).into_iter().collect();
        }
        match self.projects.projects.get(project) {
            Some(known) => known.trusted(&me, &|id, kid| self.is_gone(id, kid)),
            None => BTreeSet::from([me]),
        }
    }

    /// Words over everybody `project`'s text is sealed to and the Devices each signed out: the
    /// same at every member who was sent the same.
    pub(super) fn words_to_compare(&self, project: &str) -> String {
        let me = self.own_id();
        let mut text = String::new();
        for id in self.trusted(project) {
            let theirs = format!("{id}/");
            let others = self.pad.others_signed_out.iter();
            let gone: Vec<&str> = if id == me {
                self.pad.signed_out.keys().map(String::as_str).collect()
            } else {
                others.filter_map(|g| g.strip_prefix(&theirs)).collect()
            };
            text += &format!("{id} {}\n", gone.join(" "));
        }
        words(&text)
    }

    /// Stops sealing to whoever is not trusted any more, and asks the node for the Devices of
    /// whoever is now.
    pub(super) fn trust_changed(&mut self, project: &str, before: &BTreeSet<String>) {
        let trusted = self.trusted(project);
        self.doubt_notes();
        if let Some(mut devices) = self.roster.remove(project) {
            devices.retain(|d: &BoundDevice| trusted.contains(d.id_fp.as_str()));
            self.on_roster(project, devices);
        }
        if self.online && !trusted.is_subset(before) {
            self.ask_directory(project);
        }
    }

    pub(super) fn ask_directory(&mut self, project: &str) {
        let ask = PadDirectory {
            project: project.to_owned(),
            members: None,
            retention_ms: None,
        };
        match SwMessage::Unsigned(Payload::PadDirectory(ask)).to_bytes() {
            Ok(bytes) => self.send(bytes),
            Err(e) => log::error!("asking for a directory: {e:?}"),
        }
    }

    /// Tells this Person's other Devices who owns a project joined from here.
    pub(super) fn tell_joined(&mut self, project: &str) {
        let me = self.own_id();
        let Some(known) = self.projects.projects.get_mut(project) else {
            return;
        };
        if known.role == Role::Requested {
            known.role = Role::Member;
        }
        let owner = known.owner.clone();
        let first_hand = known.owner_from.is_none() && !owner.is_empty() && owner != me;
        if !first_hand || !self.membership.joined_told.insert(project.to_owned()) {
            return;
        }
        self.save_projects();
        let sent = person(&owner).and_then(|owner| {
            let joined = Payload::Joined(Joined {
                project: project.to_owned(),
                owner,
                proof: Bytes(self.own_proof()?),
            });
            self.signed(joined)
        });
        match sent {
            Ok((bytes, _)) => self.send(bytes),
            Err(e) => log::warn!("telling your other devices who owns {project}: {e}"),
        }
    }
}
