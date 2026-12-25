//! The decisions an owner makes on this Device about who is in a project (27). They hold here
//! from the moment they are made, and are sent to the node until it has them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sw_model::membership::{Stand, Statement};
use sw_model::space::owner_of;
use sw_protocol::payload::members::LET_IN_MAX;
use sw_protocol::payload::{Members, Payload};

use super::members::person;
use super::onboard::words;
use super::pad::hex32;
use super::{Daemon, now_ms};
use crate::projects::{Known, Role, Said};

impl Daemon {
    /// The list to send with the acceptance of `request_id`, for a request to join a project,
    /// and whom it lets in.
    pub(super) fn admit(&mut self, request_id: &str) -> Result<(Option<Payload>, Value), String> {
        let shown = self
            .membership
            .shown
            .get(request_id)
            .cloned()
            .ok_or("list the requests first (sw-mcp join list) and compare the fingerprint")?;
        if shown.disputed {
            return Err(
                "the node named two people for this request: refuse it, and make a new invite"
                    .into(),
            );
        }
        let who = json!({ "person": shown.person, "fingerprint": words(&shown.person), "project": shown.project });
        let list = match shown.project {
            Some(project) => Some(self.change_members(&project, &[shown.person], &[])?),
            None => None,
        };
        Ok((list, who))
    }

    /// Signs what this Device decides about `project`. It holds here from now on, whatever
    /// becomes of it at the node.
    pub(super) fn change_members(
        &mut self,
        project: &str,
        confirm: &[String],
        remove: &[String],
    ) -> Result<Payload, String> {
        let me = self.own_id();
        if owner_of(project).is_some() || me.is_empty() {
            return Err("not a project".into());
        }
        for id in confirm.iter().chain(remove) {
            person(id)?;
        }
        if confirm.iter().any(|id| *id == me || remove.contains(id)) {
            return Err("name each person once, and not yourself".into());
        }
        let owner = self.owner_known(project);
        if owner.as_ref().is_some_and(|o| *o != me) {
            return Err("NotAuthorized: only the project's owner decides who is in it".into());
        }
        let known = self.projects.projects.get(project);
        if known.is_some() && owner.is_none() {
            return Err(format!(
                "this device does not know who owns it; say so first: sw-mcp project owner {project} <id>"
            ));
        }
        if known.is_none_or(|k| !k.is_listed()) {
            self.name_them_all(project, confirm, remove)?;
        }
        let before = self.trusted(project);
        let new = Known::new(project.to_owned(), Role::Owner, me.clone(), now_ms());
        let known = self.projects.projects.get(project);
        let mut known = known.cloned().unwrap_or(new);
        let set = |ids: &[String]| ids.iter().cloned().collect();
        known.name_owner(&me, None);
        let payload = self.decide(project, &mut known, &set(confirm), &set(remove))?;
        self.projects.projects.insert(project.to_owned(), known);
        self.trust_changed(project, &before);
        self.saved()?;
        Ok(payload)
    }

    /// The first statement leaves out whoever it does not name: says who that would be.
    fn name_them_all(
        &self,
        project: &str,
        confirm: &[String],
        remove: &[String],
    ) -> Result<(), String> {
        let Some(all) = self.membership.unconfirmed.get(project) else {
            return Err("the node has not said who it lists there".into());
        };
        let named = |p: &&String| confirm.contains(p) || remove.contains(p);
        let left: BTreeSet<&String> = all.iter().filter(|p| !named(p)).collect();
        if left.is_empty() {
            return Ok(());
        }
        Err(format!(
            "the node lists members no device of yours has confirmed; name each one in `sw-mcp project members {project} --confirm <id>` or `--remove <id>`: {left:?}"
        ))
    }

    /// This Device lets `ins` in and takes `outs` out of its Person's project.
    pub(super) fn decide(
        &self,
        project: &str,
        known: &mut Known,
        ins: &BTreeSet<String>,
        outs: &BTreeSet<String>,
    ) -> Result<Payload, String> {
        let kid = self.own_kid();
        let mut next = known.decisions.clone();
        next.decide(&kid, ins, outs, now_ms());
        let held = known.decisions.by.get(&kid);
        let adds = |id: &String| held.is_none_or(|h| !h.people.contains_key(id));
        if next.by[&kid].people.len() > LET_IN_MAX && ins.iter().any(adds) {
            return Err(format!(
                "one device lets at most {LET_IN_MAX} people into a project; do it on another one of yours"
            ));
        }
        let list = self.list_payload(project, &next)?;
        let new = |p: &&String| !known.decisions.lets_in(&kid, p);
        let new: Vec<String> = ins.iter().filter(new).cloned().collect();
        known.new_in.extend(new);
        known.new_in.retain(|p| !outs.contains(p));
        for theirs in known.put_out.values_mut() {
            theirs.retain(|p| !ins.contains(p) && !outs.contains(p));
        }
        known.decisions = next;
        known.signed_at.insert(kid, now_ms());
        known.list_due = true;
        Ok(list)
    }

    pub(super) fn list_payload(&self, project: &str, said: &Said) -> Result<Payload, String> {
        let own = said.by.get(&self.own_kid());
        let own = own.ok_or("nothing was decided here")?;
        let read = |r: &BTreeMap<String, u64>| {
            let read = r.iter().map(|(k, at)| Ok((hex32(k)?, *at)));
            read.collect::<Result<BTreeMap<_, _>, String>>()
        };
        let stand = |s: &Stand<String>| {
            Ok::<_, String>(Stand {
                read: s.read.as_ref().map(read).transpose()?,
                out_at: s.out_at,
            })
        };
        let people = own.people.iter().map(|(p, s)| Ok((person(p)?, stand(s)?)));
        let statement = Statement {
            seq: own.seq,
            people: people.collect::<Result<_, String>>()?,
        };
        let list = Members::new(project.to_owned(), &statement, self.own_proof()?);
        list.map(Payload::Members).map_err(|e| format!("{e:?}"))
    }

    /// Who is in `project`, for its owner's eyes. Whom this Device took out and another one of
    /// theirs has let in is named with that one: if nobody did that, it is in a thief's hands.
    pub(super) fn member_list(&self, project: &str) -> Value {
        let Some(known) = self.projects.projects.get(project) else {
            return Value::Null;
        };
        let gone = |id: &str, kid: &str| self.is_gone(id, kid);
        let members = known.let_in(&gone);
        let own = known.decisions.by.get(&self.own_kid());
        let mut again: BTreeMap<&String, Vec<String>> = BTreeMap::new();
        for (person, stand) in own.into_iter().flat_map(|s| &s.people) {
            if stand.read.is_some() || !members.contains(person) {
                continue;
            }
            let lets_in = |s: &&Statement<String, String>| {
                s.people.get(person).is_some_and(|s| s.read.is_some())
            };
            let by = known
                .decisions
                .by
                .iter()
                .filter(|(k, s)| !gone(&known.owner, k) && lets_in(s));
            again.insert(person, by.map(|(k, _)| self.known_name(k)).collect());
        }
        json!({ "project": project, "members": members,
            "taken_out_here_but_let_in_by": again,
            "signed_at": self.signed_at(project),
            "at_the_node": !known.list_due })
    }

    /// When the newest statement of each of the owner's Devices held here was signed.
    pub(super) fn signed_at(&self, project: &str) -> BTreeMap<String, u64> {
        let known = self.projects.projects.get(project);
        let at = known.into_iter().flat_map(|k| &k.signed_at);
        at.map(|(kid, at)| (kid.get(..8).unwrap_or(kid).to_owned(), *at))
            .collect()
    }

    /// The user says who owns a project this Device was joined to by another one.
    pub(super) fn name_owner(&mut self, project: &str, owner: &str) -> Result<Value, String> {
        person(owner)?;
        let before = self.trusted(project);
        if let Some(held) = self.owner_known(project).filter(|o| o != owner) {
            return Err(format!("its owner is {held}"));
        }
        let known = self.projects.projects.get_mut(project);
        let known = known.ok_or("not a project known here (see sw-mcp project list)")?;
        known.name_owner(owner, None);
        self.trust_changed(project, &before);
        self.saved()?;
        Ok(json!({ "project": project, "owner": owner, "fingerprint": words(owner) }))
    }
}
