#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Who may move a hand-off, from where to where: the whole table, against every other move.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use sw_model::handoff::after;
use sw_model::handoff::{Actor as A, Asked, NotAllowed, State as S, Step as T};

const ACTORS: [A; 5] = [
    A::Offerer,
    A::OffererMachine,
    A::Taker,
    A::TakerMachine,
    A::Person,
];
const OFFERER: S = S::Asked(Asked::Offerer);
const OWNER: S = S::Asked(Asked::Owner);

/// Every move that changes the state, and nothing else does.
const MOVES: &[(S, &[A], T, S)] = &[
    (S::Offered, &[A::Taker], T::Taken, S::Working),
    (
        S::Offered,
        &[A::Taker, A::TakerMachine],
        T::Declined,
        S::Declined,
    ),
    (S::Working, &[A::Taker], T::Asks(Asked::Offerer), OFFERER),
    (S::Working, &[A::Taker], T::Asks(Asked::Owner), OWNER),
    (OFFERER, &[A::Offerer, A::Person], T::Answered, S::Working),
    (OWNER, &[A::Person], T::Answered, S::Working),
    (S::Working, &[A::Taker], T::Finished, S::Finished),
    (S::Finished, &[A::Offerer], T::Checked, S::Checked),
    (S::Finished, &[A::Offerer], T::SentBack, S::Working),
    (
        S::Offered,
        &[A::Offerer, A::Person],
        T::Cancelled,
        S::Cancelled,
    ),
    (
        S::Working,
        &[A::Offerer, A::Person],
        T::Cancelled,
        S::Cancelled,
    ),
    (
        OFFERER,
        &[A::Offerer, A::Person],
        T::Cancelled,
        S::Cancelled,
    ),
    (OWNER, &[A::Offerer, A::Person], T::Cancelled, S::Cancelled),
    (
        S::Finished,
        &[A::Offerer, A::Person],
        T::Cancelled,
        S::Cancelled,
    ),
];

#[test]
fn only_the_listed_moves_change_where_it_stands() {
    let mut moved = 0;
    for from in S::ALL {
        for by in ACTORS {
            for step in T::ALL {
                let listed = MOVES
                    .iter()
                    .find(|(f, who, s, _)| (f, s) == (from, step) && who.contains(&by));
                match (after(*from, by, *step), listed) {
                    (Ok(to), Some((.., want))) => {
                        assert!(step.is_move());
                        assert_eq!(to, *want, "{from:?} {by:?} {step:?}");
                        moved += 1;
                    }
                    (Ok(to), None) => assert_eq!(to, *from, "{by:?} {step:?} moved it"),
                    (Err(e), Some(_)) => panic!("{from:?} {by:?} {step:?}: {e:?}"),
                    (Err(_), None) => {}
                }
            }
        }
    }
    let listed: usize = MOVES.iter().map(|(_, who, ..)| who.len()).sum();
    assert_eq!(moved, listed);
}

#[test]
fn a_machine_says_only_what_needs_no_judgement() {
    for by in [A::OffererMachine, A::TakerMachine] {
        for from in S::ALL {
            for step in T::ALL {
                let declines = (*step, *from) == (T::Declined, S::Offered);
                if let Ok(to) = after(*from, by, *step) {
                    assert!(to == *from || declines, "{by:?} {step:?}");
                }
            }
        }
    }
    let quiet = |s| after(s, A::TakerMachine, T::Quiet);
    assert_eq!(quiet(S::Working), Ok(S::Working));
    assert_eq!(quiet(S::Finished), Err(NotAllowed::NotNow));
    assert_eq!(
        after(S::Working, A::Offerer, T::Quiet),
        Err(NotAllowed::NotYours)
    );
}

#[test]
fn an_agent_never_answers_what_the_owner_was_asked() {
    assert_eq!(
        after(OWNER, A::Offerer, T::Answered),
        Err(NotAllowed::NotYours)
    );
    assert_eq!(after(OWNER, A::Person, T::Answered), Ok(S::Working));
    assert_eq!(
        after(OFFERER, A::Offerer, T::Answered),
        Ok(S::Working),
        "control: a question to whoever offered it"
    );
}

#[test]
fn every_state_and_step_has_one_name() {
    for s in S::ALL {
        assert_eq!(S::parse(s.name()), Some(*s));
    }
    for t in T::ALL {
        assert_eq!(T::parse(t.name()), Some(*t));
    }
    assert_eq!((S::parse(""), T::parse("Taken")), (None, None));
    let held: Vec<&S> = S::ALL.iter().filter(|s| s.is_held()).collect();
    assert_eq!(held, [&S::Working, &OFFERER, &OWNER]);
    let over = S::ALL.iter().filter(|s| !s.is_open()).count();
    assert_eq!(over, 3);
}
