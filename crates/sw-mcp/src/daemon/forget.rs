//! What changes here when a Device was signed out: nothing is sealed to it or read from it, and
//! whom it alone let into a project, or named as its owner, is out (`sw_model::membership`).

use std::collections::{BTreeMap, BTreeSet};

use sw_protocol::payload::pad::pad_limits;

use super::{Daemon, now_ms};
use crate::pad::state::{EventKind, SignedOut};

/// People, by project.
type People = BTreeMap<String, BTreeSet<String>>;

/// What a signed-out Device had said that the user may want to say again.
#[derive(Debug, Default)]
pub(super) struct Forgotten {
    /// Whom it alone had let in or named as the owner: they are out.
    pub(super) let_in: People,
    /// Whom it had taken out: they stay out.
    pub(super) taken_out: People,
    /// This Person's Devices (`kid`) it had signed out. A thief may have done that.
    pub(super) signed_out: Vec<String>,
}

impl Daemon {
    /// This Person's Device `kid` was signed out by the one named `from`. `ordered` if that is
    /// this one: whether the user vouches for what it said until now.
    pub(super) fn forget_device(
        &mut self,
        kid: &str,
        order: SignedOut,
        from: &str,
        ordered: Option<bool>,
    ) -> Forgotten {
        if let Some(held) = self.pad.signed_out.get(kid) {
            // The order of a Device signed out since is refused by whoever hears of it now.
            if self.pad.signed_out.contains_key(&held.by) {
                self.pad.signed_out.insert(kid.to_owned(), order);
                self.save_pad();
            }
            return Forgotten::default();
        }
        let name = self.known_name(kid);
        log::warn!("device {name} was signed out from {from}");
        let before = self.people();
        self.pad.signed_out.insert(kid.to_owned(), order);
        let had_ordered = self.ordered_by(kid);
        let mut done = Forgotten::default();
        if let Some(keep) = ordered {
            done.taken_out = self.take_over(kid, keep, &before);
            if keep {
                self.pad.sign_outs_due.extend(had_ordered);
            } else {
                done.signed_out = had_ordered;
            }
        }
        let after = self.people();
        let mut text = format!("{name} was signed out from {from}");
        for (project, were) in before {
            let left: BTreeSet<String> = were.difference(&after[&project]).cloned().collect();
            if left.is_empty() {
                continue;
            }
            let people: Vec<&str> = left.iter().map(String::as_str).collect();
            let called = self.projects.name_of(&project).unwrap_or(&project);
            text += &format!(
                " · only it had let into {called}, or named as its owner: {}; they are out until confirmed again",
                people.join(", ")
            );
            done.let_in.insert(project, left);
        }
        for (project, people) in &done.taken_out {
            let people: Vec<&str> = people.iter().map(String::as_str).collect();
            let called = self.projects.name_of(project).unwrap_or(project);
            text += &format!(
                " · it had taken out of {called}: {}; they stay out",
                people.join(", ")
            );
        }
        for other in &done.signed_out {
            text += &format!(" · it had signed out {}", self.known_name(other));
        }
        let exp = now_ms() + pad_limits::LIFETIME_MS;
        let key = format!("signout/{kid}");
        // One signed out before this Device ever heard of it, and that changes nothing, is no news.
        let known = self.pad.devices.as_ref();
        let known = known.is_some_and(|d| d.contains_key(kid));
        if known || !done.let_in.is_empty() {
            self.pad
                .notice_in(EventKind::DeviceSignedOut, &key, &name, &text, exp);
        }
        // The others may have lost an owner's name with it: say it again.
        self.membership.joined_told.clear();
        self.save_projects();
        self.drop_from_rosters();
        self.end_notes_of(kid);
        self.end_hands_with(kid);
        self.save_pad();
        self.wake_pad();
        done
    }

    /// The owner and everybody let in, of each project.
    fn people(&self) -> People {
        let of = |project: &String| {
            let mut all = self.let_in(project);
            all.extend(self.owner_known(project));
            all
        };
        let projects = self.projects.projects.keys();
        projects.map(|p| (p.clone(), of(p))).collect()
    }

    /// The Devices `kid` had signed out. Those orders are refused by whoever hears first that
    /// `kid` is out itself.
    fn ordered_by(&self, kid: &str) -> Vec<String> {
        let all = self.pad.signed_out.iter();
        all.filter(|(k, s)| s.by == kid && *k != kid)
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// What `kid` decided about this Person's projects is decided by this Device from now on:
    /// its removals, which it returns, and its admissions if the user vouches for them.
    fn take_over(&mut self, kid: &str, keep: bool, before: &People) -> People {
        let mut taken = People::new();
        let me = self.own_id();
        let mut projects = std::mem::take(&mut self.projects.projects);
        for (project, known) in &mut projects {
            if keep && known.owner_from.as_deref() == Some(kid) {
                known.owner_from = None;
            }
            if known.owner != me {
                continue;
            }
            let gone = |id: &str, k: &str| self.is_gone(id, k);
            let still = known.let_in(&gone);
            let mut outs = known
                .decisions
                .removed_by(&kid.to_owned(), &|k| gone(&me, k));
            let mut ins: BTreeSet<String> = BTreeSet::new();
            if keep {
                ins.extend(before[project].difference(&still).cloned());
                ins.remove(&me);
            }
            outs.retain(|p| !ins.contains(p));
            if (!ins.is_empty() || !outs.is_empty())
                && let Err(e) = self.decide(project, known, &ins, &outs)
            {
                log::error!("taking over the members of {project}: {e}");
            }
            // Somebody nobody lets in any more is out without that; the user hears of them too.
            let are = known.let_in(&gone);
            outs.extend(known.put_out.remove(kid).unwrap_or_default());
            outs.retain(|p| !are.contains(p));
            if !outs.is_empty() {
                taken.insert(project.clone(), outs);
            }
        }
        self.projects.projects = projects;
        taken
    }

    /// The same for a Device of someone else's, which only they can sign out.
    pub(super) fn forget_other(&mut self, id_fp: &str, kid: &str) {
        if self.pad.others_signed_out.insert(format!("{id_fp}/{kid}")) {
            log::info!("{id_fp} signed out a device");
            self.drop_from_rosters();
            self.end_notes_of(kid);
            self.save_pad();
        }
    }

    /// Whoever holds it may have left a question for an agent here to answer.
    fn end_notes_of(&mut self, kid: &str) {
        for n in self.pad.received.values_mut() {
            n.acked |= n.from.kid.as_deref() == Some(kid);
        }
    }

    pub(super) fn drop_from_rosters(&mut self) {
        for (project, mut devices) in std::mem::take(&mut self.roster) {
            let trusted = self.trusted(&project);
            devices.retain(|d| !self.is_signed_out(d) && trusted.contains(d.id_fp.as_str()));
            self.on_roster(&project, devices);
        }
        self.doubt_notes();
    }

    /// A note still held from somebody who is not in its project any more says so.
    pub(super) fn doubt_notes(&mut self) {
        let mut received = std::mem::take(&mut self.pad.received);
        for n in received.values_mut().filter(|n| n.confirmed) {
            n.confirmed = self.trusted(&n.project).contains(&n.from.id_fp);
        }
        self.pad.received = received;
    }
}
