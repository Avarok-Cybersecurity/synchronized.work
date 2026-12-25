#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a shown checkout publishes: by default nothing that says what the work is.

use sw_mcp::shown::{Activity, Counts, ShownAs, Working, agent_name, publishes, withholds};
use sw_model::Lane;

const AT: u64 = 1_800_000_000_000;

fn shown(summaries: bool) -> ShownAs {
    ShownAs {
        task: "a1b2c3d4".into(),
        label: "sample label".into(),
        summaries,
    }
}

fn busy() -> Activity {
    Activity {
        working: vec![Working {
            agent: "secret-agent".into(),
            branch: Some("secret-branch".into()),
            summary: "secret summary".into(),
        }],
        counts: [
            ("a".to_owned(), Counts::new(1, 3).unwrap()),
            ("b".to_owned(), Counts::new(2, 4).unwrap()),
        ]
        .into(),
        last_ms: Some(AT + 61_000),
    }
}

#[test]
fn by_default_the_line_is_counts_and_a_rounded_time_alone() {
    assert_eq!(
        busy().line(&shown(false)),
        "3 of 7 done (42%) · last active 08:00 UTC"
    );
    assert_eq!(Activity::default().line(&shown(false)), "no activity yet");
}

#[test]
fn summaries_and_branches_are_there_only_when_asked_for() {
    let line = busy().line(&shown(true));
    assert!(line.ends_with("secret summary [secret-branch]"), "{line}");
    assert!(!line.contains("secret-agent"));
}

#[test]
fn the_state_follows_who_works_and_what_was_counted() {
    let mut a = busy();
    assert_eq!(a.lane(), Lane::Running);
    a.working.clear();
    assert_eq!(a.lane(), Lane::Waiting);
    a.counts = [("a".to_owned(), Counts::new(3, 3).unwrap())].into();
    assert_eq!(a.lane(), Lane::Done);
    assert_eq!(Activity::default().lane(), Lane::Waiting);
}

#[test]
fn counts_are_checked() {
    assert!(Counts::new(0, 0).is_err());
    assert!(Counts::new(4, 3).is_err());
    assert_eq!(Counts::new(0, 3).unwrap().percent(), 0);
}

#[test]
fn the_user_is_told_exactly_that() {
    let list = publishes(&shown(false), "build-box", None).join("\n");
    assert!(list.contains("sample label") && list.contains("build-box-a1b2"));
    assert!(!list.contains("summary") && !list.contains("project's name"));
    assert!(withholds(&shown(false)).contains("summaries"));
    let more = publishes(&shown(true), "build-box", Some("Board")).join("\n");
    assert!(more.contains("summary and its branch") && more.contains("\"Board\""));
    assert!(!withholds(&shown(true)).contains("summaries"));
    assert_eq!(agent_name("build-box", "a1b2c3d4"), "build-box-a1b2");
}
