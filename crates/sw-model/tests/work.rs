#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! When two agents' work overlaps, and that one repository has one key however it was cloned.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use sw_model::work::{Closeness, Work, overlap, repo_key};

fn work(repo: &str, branch: &str, files: &[&str]) -> Work {
    Work {
        agent: "a".into(),
        repo: repo.into(),
        branch: Some(branch.into()),
        files: files.iter().map(|f| (*f).to_owned()).collect(),
        summary: String::new(),
    }
}

fn near(a: &[&str], b: &[&str]) -> (Closeness, Vec<String>) {
    let o = overlap(&work("r", "x", a), &work("r", "y", b)).unwrap();
    let back = overlap(&work("r", "y", b), &work("r", "x", a)).unwrap();
    assert_eq!(o, back, "overlap is symmetric");
    (o.closeness, o.files)
}

#[test]
fn a_file_and_the_directory_that_holds_it_overlap() {
    let hit = |a: &[&str], b: &[&str], file: &str| {
        assert_eq!(
            near(a, b),
            (Closeness::Files, vec![file.to_owned()]),
            "{a:?} {b:?}"
        );
    };
    hit(&["src/a.rs"], &["src/a.rs"], "src/a.rs");
    hit(&["./src/a.rs"], &["src//a.rs"], "src/a.rs");
    hit(&["src/"], &["src/a.rs"], "src/a.rs");
    hit(&["src/**/*.rs"], &["src/deep/a.rs"], "src/deep/a.rs");
    hit(&["."], &["src/a.rs"], "src/a.rs");
    hit(&["src\\a.rs"], &["src/a.rs"], "src/a.rs");
    // Controls: a sibling, and a name that only starts the same, do not.
    assert_eq!(near(&["src/a.rs"], &["src/b.rs"]).0, Closeness::Repo);
    assert_eq!(near(&["src"], &["src2/a.rs"]).0, Closeness::Repo);
}

#[test]
fn one_branch_collides_without_a_common_file_and_another_repository_never_does() {
    let mine = work("r", "main", &["a.rs"]);
    let same_branch = overlap(&mine, &work("r", "main", &["b.rs"])).unwrap();
    assert_eq!(same_branch.closeness, Closeness::Branch);
    assert!(same_branch.closeness.collides());
    let other_branch = overlap(&mine, &work("r", "topic", &["b.rs"])).unwrap();
    assert_eq!(other_branch.closeness, Closeness::Repo);
    assert!(!other_branch.closeness.collides(), "ordinary parallel work");
    assert_eq!(overlap(&mine, &work("s", "main", &["a.rs"])), None);
    // Two detached checkouts name no branch, so they share none.
    let mut detached = work("r", "main", &["b.rs"]);
    detached.branch = None;
    let o = overlap(&detached, &detached.clone()).unwrap();
    assert_eq!(o.closeness, Closeness::Files);
    detached.files.clear();
    let o = overlap(&detached, &detached.clone()).unwrap();
    assert_eq!(o.closeness, Closeness::Repo);
}

#[test]
fn every_spelling_of_a_remote_is_one_key_and_carries_no_credential() {
    for remote in [
        "https://github.com/Owner/Repo.git",
        "https://github.com/owner/repo/",
        "https://user:ghp_secret@github.com/Owner/Repo.git",
        "git@github.com:Owner/Repo.git",
        "ssh://git@github.com:22/Owner/Repo.git\n",
    ] {
        assert_eq!(
            repo_key(remote).as_deref(),
            Some("github.com/owner/repo"),
            "{remote}"
        );
    }
    for path in [
        "/srv/git/repo.git",
        "C:\\repo",
        "file:///srv/repo",
        "../repo",
        "",
    ] {
        assert_eq!(repo_key(path), None, "{path}");
    }
}
