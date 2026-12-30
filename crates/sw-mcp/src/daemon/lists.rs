//! What arrives about a project's members: the statements of its owner's Devices (27) and, from
//! this Person's own other Devices, who the owner is (28). Both are verified against the pinned
//! issuer before anything is taken from them.

use std::collections::BTreeSet;

use data_encoding::HEXLOWER;
use sw_model::space::owner_of;
use sw_protocol::gate::{verify_joined, verify_members};
use sw_protocol::payload::limits::MAX_CLOCK_SKEW_MS;
use sw_protocol::payload::members::{MEMBERS_MAX, SIGNERS_MAX};
use sw_protocol::payload::pad::pad_limits;
use sw_protocol::signed::SwMessage;

use super::devices::kid;
use super::onboard::{Awaited, OnboardWait, words};
use super::{Daemon, now_ms};
use crate::adapters::CitadelIdentity;
use crate::ipc::Request;
use crate::pad::state::EventKind;
use crate::projects::{Known, Role};

fn listed(ids: impl Iterator<Item = String>) -> String {
    let ids: Vec<String> = ids.collect();
    if ids.is_empty() {
        "nobody".to_owned()
    } else {
        ids.join(", ")
    }
}

impl Daemon {
    pub(super) fn on_membership(&mut self, bytes: &[u8]) {
        let result = match SwMessage::from_bytes(bytes) {
            Ok(m @ SwMessage::Signed { typ: 27, .. }) => self.list_in(&m),
            Ok(m) => self.joined_in(&m),
            Err(e) => Err(format!("{e:?}")),
        };
        if let Err(why) = result {
            log::warn!("refused a word on a project's members: {why}");
        }
    }

    fn issuer(&self) -> Result<&[u8], String> {
        let signed_in = self.signed_in.as_ref().ok_or("not signed in")?;
        Ok(&signed_in.issuer_pk)
    }

    /// The project whose first list `request` makes, if the node has not said yet whom it lists
    /// there: that list has to name them all.
    pub(super) fn unlisted(&self, request: &Request) -> Option<String> {
        let project = match request {
            Request::ProjectMembers { project, .. } => project,
            Request::JoinAnswer {
                request_id,
                accept: true,
                ..
            } => self.membership.shown.get(request_id)?.project.as_ref()?,
            _ => return None,
        };
        let known = self.projects.projects.get(project);
        // One of this Person's other Devices may have made it: this one asks all the same.
        let unlisted = known.is_none_or(|k| k.owner == self.own_id() && !k.is_listed());
        let unsaid = !self.membership.unconfirmed.contains_key(project);
        (unlisted && unsaid && owner_of(project).is_none()).then(|| project.clone())
    }

    /// The node said who it lists in `project`: whatever waited for that goes on.
    pub(super) fn listed_now(&mut self, project: &str) {
        let waits =
            |w: &mut OnboardWait| matches!(&w.awaited, Awaited::Directory(p, _) if p == project);
        let waiting: Vec<OnboardWait> = self.onboard.extract_if(.., waits).collect();
        for wait in waiting {
            if let Awaited::Directory(_, request) = wait.awaited {
                self.onboard_deferred(*request, wait.reply);
            }
        }
    }

    pub(super) fn let_in(&self, project: &str) -> BTreeSet<String> {
        let known = self.projects.projects.get(project);
        known.map_or_else(BTreeSet::new, |k| {
            k.let_in(&|id, kid| self.is_gone(id, kid))
        })
    }

    fn list_in(&mut self, message: &SwMessage) -> Result<(), String> {
        let m = verify_members(message, self.issuer()?, &CitadelIdentity)
            .map_err(|e| format!("{e:?}"))?;
        let (project, by) = (m.list.project.clone(), m.by.id_fp.as_str().to_owned());
        if owner_of(&project).is_some() {
            return Err("a private space has no members but its own".into());
        }
        if m.iat > now_ms().saturating_add(MAX_CLOCK_SKEW_MS) {
            return Err("signed in the future".into());
        }
        let (signer, me) = (kid(&m.by), self.own_id());
        let (mine, here) = (by == me, signer == self.own_kid());
        // A signed-out Device lets nobody in any more, but whom it took out stays out.
        let gone = self.is_signed_out(&m.by);
        if mine && !gone {
            self.saw_device(&m.by);
        }
        let (before, were) = (self.trusted(&project), self.let_in(&project));
        let owner = self.owner_known(&project);
        // This Person's own signature says that they are the owner.
        let news = mine && !gone && owner.is_none();
        if news {
            let new = || Known::new(project.clone(), Role::Owner, me.clone(), now_ms());
            let known = self.projects.projects.entry(project.clone());
            let known = known.or_insert_with(new);
            known.name_owner(&me, (!here).then(|| signer.clone()));
        }
        let known = self.projects.projects.get_mut(&project);
        let known = known.ok_or("the owner of this project is not known here")?;
        if known.owner != by {
            return Err(format!("{by} does not own {project}"));
        }
        let held = &known.decisions.by;
        if held.len() >= SIGNERS_MAX && !held.contains_key(&signer) {
            if mine {
                let text = format!("on {}: a list this device has no room for", m.by.name);
                self.tell_change(&project, &text);
            }
            return Err("more lists than an owner has devices".into());
        }
        let statement = m.list.statement();
        let statement = statement.renamed(|k| HEXLOWER.encode(k), |p| p.as_str().to_owned());
        let seq = statement.seq;
        if here {
            // The node has this one, whatever was decided here since. Somebody it lets in may
            // have been taken out after it, and let in again: that is another admission.
            let now = known.decisions.by.get(&signer);
            let same =
                |p: &String| now.is_some_and(|now| now.people.get(p) == statement.people.get(p));
            known.at_node = true;
            known.new_in.retain(|p| !same(p));
        }
        if known.decisions.take(signer.clone(), statement) {
            known.signed_at.insert(signer.clone(), m.iat);
        }
        known.decisions.trim(&signer, MEMBERS_MAX);
        if here
            && known
                .decisions
                .by
                .get(&signer)
                .is_some_and(|s| s.seq == seq)
        {
            known.list_due = false;
            known.new_in.clear();
        }
        self.save_projects();
        let are = self.let_in(&project);
        if mine && !here && (news || were != are) {
            let text = format!(
                "on {}: let in {} · took out {}",
                m.by.name,
                listed(are.difference(&were).cloned()),
                listed(were.difference(&are).cloned())
            );
            if let Some(known) = self.projects.projects.get_mut(&project) {
                let put_out = known.put_out.entry(signer).or_default();
                let room = MEMBERS_MAX.saturating_sub(put_out.len());
                put_out.extend(were.difference(&are).take(room).cloned());
            }
            self.save_projects();
            self.tell_change(&project, &text);
        }
        self.trust_changed(&project, &before);
        Ok(())
    }

    /// Another Device of this Person's own decided something here: whoever holds it, the user
    /// hears of it.
    pub(super) fn tell_change(&mut self, project: &str, text: &str) {
        let name = self.projects.name_of(project).unwrap_or(project).to_owned();
        let key = format!("members/{project}/{}", now_ms());
        let exp = now_ms() + pad_limits::LIFETIME_MS;
        self.pad
            .notice_in(EventKind::MembersChanged, &key, &name, text, exp);
        self.save_pad();
        self.wake_pad();
    }

    pub(super) fn owner_known(&self, project: &str) -> Option<String> {
        let known = self.projects.projects.get(project)?;
        let owner = known.owner_known(&self.own_id(), &|id, kid| self.is_gone(id, kid));
        owner.map(str::to_owned)
    }

    fn joined_in(&mut self, message: &SwMessage) -> Result<(), String> {
        let (by, j) = verify_joined(message, self.issuer()?, &CitadelIdentity)
            .map_err(|e| format!("{e:?}"))?;
        if by.id_fp.as_str() != self.own_id() || self.is_signed_out(&by) {
            return Err("not signed by a device of yours".into());
        }
        self.saw_device(&by);
        // What the invite said here, or another Device said first, wins.
        if self.owner_known(&j.project).is_some() {
            return Ok(());
        }
        let before = self.trusted(&j.project);
        let owner = j.owner.as_str();
        let new = || Known::new(j.project.clone(), Role::Member, owner.to_owned(), now_ms());
        let known = self.projects.projects.entry(j.project.clone());
        known.or_insert_with(new).name_owner(owner, Some(kid(&by)));
        self.save_projects();
        if kid(&by) != self.own_kid() {
            let text = format!(
                "on {}: this account is in it, and its owner is {owner} ({})",
                by.name,
                words(owner)
            );
            self.tell_change(&j.project, &text);
        }
        self.trust_changed(&j.project, &before);
        Ok(())
    }
}
