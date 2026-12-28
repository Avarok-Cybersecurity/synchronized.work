#![allow(clippy::unwrap_used)] // tests fail loudly by design

//! What this Device keeps about its projects: whom it may seal to, and who owns them.

use std::collections::BTreeSet;

use sw_mcp::projects::{Known, Projects, Role};

const NOBODY: &dyn Fn(&str, &str) -> bool = &|_, _| false;

fn known(role: Role) -> Known {
    Known::new("n".into(), role, "o".into(), 1)
}

fn decide(k: &mut Known, ins: &[&str], outs: &[&str]) {
    let set = |all: &[&str]| all.iter().map(|p| (*p).to_owned()).collect();
    k.decisions
        .decide(&"desk".to_owned(), &set(ins), &set(outs), 1);
}

fn names(k: &Known, gone: &dyn Fn(&str, &str) -> bool) -> String {
    let all: BTreeSet<String> = k.trusted("me", gone);
    all.into_iter().collect::<Vec<_>>().join(" ")
}

#[test]
fn only_the_owner_and_whom_they_let_in_are_sealed_to() {
    let mut k = known(Role::Member);
    assert_eq!(names(&k, NOBODY), "me o", "the invite's owner only");
    decide(&mut k, &["eve"], &[]);
    assert_eq!(names(&k, NOBODY), "me o", "nor for someone not in it");
    decide(&mut k, &["me"], &[]);
    assert_eq!(names(&k, NOBODY), "eve me o");
    let desk_gone = |id: &str, kid: &str| (id, kid) == ("o", "desk");
    assert_eq!(names(&k, &desk_gone), "me o");
    decide(&mut k, &[], &["eve"]);
    assert_eq!(names(&k, NOBODY), "me o");
}

/// The Device that named the owner is signed out: they are in doubt, but what they decided is
/// kept, so that naming them again does not make room for an older message.
#[test]
fn an_owner_in_doubt_is_not_sealed_to_and_their_removals_are_kept() {
    let mut k = known(Role::Member);
    k.owner_from = Some("stolen".into());
    decide(&mut k, &["me", "eve"], &[]);
    let old = k.decisions.by["desk"].clone();
    decide(&mut k, &[], &["eve"]);
    let gone = |id: &str, kid: &str| (id, kid) == ("me", "stolen");
    assert_eq!(names(&k, NOBODY), "me o", "control");
    assert_eq!(names(&k, &gone), "me");
    k.name_owner("o", None);
    assert!(!k.decisions.take("desk".into(), old));
    assert_eq!(names(&k, &gone), "me o");
    // Somebody else named meanwhile, and the owner again: nothing of theirs is forgotten.
    let held = k.decisions.clone();
    k.name_owner("other", None);
    assert!(!k.is_listed(), "another owner, another project");
    k.name_owner("o", None);
    assert_eq!(k.decisions, held);
}

#[test]
fn a_project_known_under_one_owner_is_not_recorded_under_another() {
    let mut p = Projects::default();
    let of = |owner: &str| Known::new("n".into(), Role::Requested, owner.into(), 1);
    assert!(p.record("a", of("o"), "me", NOBODY));
    assert!(!p.record("a", of("eve"), "me", NOBODY));
    assert_eq!(p.projects["a"].owner, "o");
    p.projects.get_mut("a").unwrap().owner_from = Some("stolen".into());
    let gone = |_: &str, kid: &str| kid == "stolen";
    assert!(p.record("a", of("eve"), "me", &gone), "control: in doubt");
}

#[test]
fn an_owned_project_stays_owned_and_the_file_round_trips() {
    let mut p = Projects::default();
    let mut owned = known(Role::Owner);
    decide(&mut owned, &["eve"], &["bob"]);
    assert!(p.record("a", owned, "o", NOBODY));
    assert!(p.record("a", known(Role::Requested), "o", NOBODY));
    assert_eq!(p.projects["a"].role, Role::Owner);
    assert!(p.projects["a"].is_listed());
    // Control: a request is recorded where nothing was.
    assert!(p.record("b", known(Role::Requested), "o", NOBODY));
    assert_eq!(p.projects["b"].role, Role::Requested);
    let again = Projects::from_json(&p.to_json().unwrap()).unwrap();
    assert_eq!(again, p);
    assert_eq!(again.name_of("a"), Some("n"));
    assert!(Projects::from_json(br#"{"projects":{},"x":1}"#).is_err());
}
