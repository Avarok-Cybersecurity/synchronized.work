#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Finding Tasks by their words and by where they are, on the real database.

use sw_model::search::Entry;
use sw_search::{STEP, TaskSearch};

fn task(id: &str, title: &str, parent: Option<&str>) -> Entry {
    Entry {
        id: id.into(),
        title: title.into(),
        parent: parent.map(str::to_owned),
    }
}

fn tree() -> Vec<Entry> {
    vec![
        task("p", "Ship the spring release", None),
        task("docs", "Write the docs", Some("p")),
        task("guide", "Install guide for Windows", Some("docs")),
        task("setup", "Installer signs itself on Windows", Some("p")),
        task("perf", "Parser is twice as fast", Some("p")),
    ]
}

fn ids(tasks: Vec<Entry>, question: &str, within: Option<&str>) -> Vec<String> {
    let found = TaskSearch::new().find(tasks, question, within, 10).unwrap();
    found.into_iter().map(|f| f.id).collect()
}

#[test]
fn a_task_is_found_by_its_words_the_nearest_first() {
    assert_eq!(
        ids(tree(), "windows install guide", None),
        ["guide", "setup"]
    );
    assert_eq!(ids(tree(), "PARSER", None), ["perf"]);
}

#[test]
fn a_word_no_task_has_finds_nothing_and_neither_does_no_word() {
    for question in ["zebra", "", "  ", "the", "?!"] {
        assert!(ids(tree(), question, None).is_empty(), "{question:?}");
    }
    assert!(ids(Vec::new(), "docs", None).is_empty());
}

#[test]
fn within_a_task_only_those_under_it_are_found_at_any_depth() {
    assert_eq!(ids(tree(), "windows", Some("docs")), ["guide"]);
    let deep = ids(tree(), "windows", Some("p"));
    assert_eq!(deep.len(), 2, "{deep:?}");
    let refused = TaskSearch::new().find(tree(), "windows", Some("nope"), 10);
    assert_eq!(refused.unwrap_err(), "no task nope");
}

#[test]
fn a_task_says_where_it_is() {
    let found = TaskSearch::new().find(tree(), "guide", None, 1).unwrap();
    assert_eq!(found[0].path, ["Ship the spring release", "Write the docs"]);
}

#[test]
fn a_renamed_or_removed_task_is_searched_as_it_is_now() {
    let mut search = TaskSearch::new();
    assert_eq!(search.find(tree(), "parser", None, 5).unwrap().len(), 1);
    let mut tasks = tree();
    tasks[4].title = "Lexer is twice as fast".into();
    assert!(
        search
            .find(tasks.clone(), "parser", None, 5)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        search.find(tasks.clone(), "lexer", None, 5).unwrap().len(),
        1
    );
    tasks.pop();
    assert!(search.find(tasks, "lexer", None, 5).unwrap().is_empty());
}

#[test]
fn tasks_that_are_in_each_other_or_in_nothing_known_still_answer() {
    let round = vec![
        task("a", "Alpha task", Some("b")),
        task("b", "Beta task", Some("a")),
        task("c", "Gamma task", Some("hidden")),
        task("d", "...", Some("a")),
        task("e", "Epsilon task", Some("e")),
        task("f", "Phi task", Some("d")),
    ];
    let found = TaskSearch::new()
        .find(round.clone(), "alpha", None, 1)
        .unwrap();
    assert_eq!(found[0].path, ["Beta task"]);
    assert_eq!(ids(round.clone(), "beta", Some("a")), ["b"]);
    assert_eq!(ids(round, "task", None).len(), 5);
}

#[test]
fn a_large_project_is_indexed_quickly_enough_to_type_against() {
    let mut tasks = vec![task("p", "The project", None)];
    tasks.extend((0..500).map(|i| {
        task(
            &format!("t{i}"),
            &format!("Step {i} of part {}", i % 9),
            Some("p"),
        )
    }));
    let mut search = TaskSearch::new();
    let found = search.find(tasks, "step 321", None, 3).unwrap();
    assert_eq!(found[0].id, "t321");
}

#[test]
fn a_large_project_is_read_a_step_at_a_time_and_answers_meanwhile() {
    // The parent sorts after its children, so they are read before it is.
    let mut tasks = vec![task("z", "The project", None)];
    let step = |i: usize| task(&format!("t{i:03}"), &format!("Step {i}"), Some("z"));
    tasks.extend((0..3 * STEP).map(step));
    let mut search = TaskSearch::new();
    let first = search.step(tasks.clone(), "step 1", 5).unwrap();
    assert!(first.more);
    assert_eq!(first.found[0].id, "t001");
    let last = |s: &mut TaskSearch| s.step(tasks.clone(), "step 95", 1).unwrap();
    assert_ne!(last(&mut search).found[0].id, "t095");
    let steps = (0..100).take_while(|_| last(&mut search).more).count();
    assert!((4..10).contains(&steps), "{steps}");
    assert_eq!(last(&mut search).found[0].id, "t095");
    // Every edge was made, whatever the order.
    let under = search.find(tasks.clone(), "step", Some("z"), 200).unwrap();
    assert_eq!(under.len(), 3 * STEP);
    // One more Task is one more to read, not all of them again.
    tasks.push(task("t999", "Step 999", Some("t001")));
    assert!(search.step(tasks.clone(), "step 999", 1).unwrap().more);
    assert!(!search.step(tasks.clone(), "step 999", 1).unwrap().more);
    let under = search.find(tasks, "step", Some("t001"), 5).unwrap();
    assert_eq!(under.len(), 1);
}

/// The index over all Tasks is approximate: of 500 near-alike titles it passed over the nearest
/// for four questions in ten, and for which ones differed between machines.
#[test]
fn the_nearest_of_many_alike_is_the_one_found_whichever_is_asked_for() {
    use sw_model::embedding::{cosine, embed};
    let title = |i: usize| format!("Step {i} of part {}", i % 9);
    let mut tasks = vec![task("p", "The project", None)];
    tasks.extend((0..500).map(|i| task(&format!("t{i}"), &title(i), Some("p"))));
    let nearest = |question: &str| {
        let like = embed(question, "");
        let all = (0..500).map(|i| (cosine(&like, &embed(&title(i), "")), i));
        let best = all.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        format!("t{}", best.unwrap().1)
    };
    let mut search = TaskSearch::new();
    let mut missed = Vec::new();
    for i in (0..500).step_by(7) {
        let question = format!("step {i}");
        let found = search.find(tasks.clone(), &question, None, 3).unwrap();
        if found[0].id != nearest(&question) {
            missed.push(i);
        }
    }
    assert_eq!(missed, [0usize; 0]);
}
