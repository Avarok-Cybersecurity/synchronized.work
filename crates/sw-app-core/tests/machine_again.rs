#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! After a failure that may pass, the App opens its session again by itself, each time after a
//! longer pause; after one that needs somebody to act, it waits to be asked.

mod support;

use support::*;
use sw_app_core::*;

fn opens(effects: &[Effect]) -> usize {
    let open = |e: &&Effect| matches!(e, Effect::SessionOpen { .. });
    effects.iter().filter(open).count()
}

/// Frames for this long, a tenth of a second each; how often the session was opened.
fn wait(app: &mut App<FixedAdvance>, ms: u64) -> usize {
    let frames = 0..ms / 100;
    frames
        .map(|_| opens(&app.handle(Input::Frame { dt_ms: 100.0 })))
        .sum()
}

fn refuse(app: &mut App<FixedAdvance>, reason: &str) -> Vec<Effect> {
    app.handle(Input::SessionOpenFailed {
        reason: reason.into(),
    })
}

fn started() -> App<FixedAdvance> {
    let mut app = app(granted(true, false), CanvasAbi::Cw5);
    app.start();
    app.handle(Input::LinkLoaded { record: None });
    app
}

#[test]
fn it_tries_again_by_itself_with_growing_pauses() {
    let mut app = started();
    let effects = refuse(&mut app, "unavailable");
    let frames = Effect::RequestFrames { on: true };
    assert!(effects.contains(&frames), "a pause needs its clock");
    for pause in PAUSES_MS
        .into_iter()
        .chain([PAUSES_MS[PAUSES_MS.len() - 1]])
    {
        assert_eq!(wait(&mut app, pause - 100), 0, "not before {pause}");
        assert_eq!(wait(&mut app, 100), 1, "after {pause}");
        assert_eq!(wait(&mut app, 1_000), 0, "one attempt at a time");
        refuse(&mut app, "unavailable");
    }
}

#[test]
fn a_node_that_answered_makes_the_next_pause_short_again() {
    let mut app = started();
    for pause in &PAUSES_MS[..3] {
        refuse(&mut app, "unavailable");
        assert_eq!(wait(&mut app, *pause), 1);
    }
    app.handle(Input::SessionOpened {
        cid: 1,
        status: HostSessionStatus::Connected,
    });
    app.handle(Input::SessionMessage {
        body: receipt([1; 32], false, "", None),
    });
    let reason = "server_gone".into();
    app.handle(Input::SessionState {
        status: HostSessionStatus::Closed { reason },
    });
    assert_eq!(wait(&mut app, PAUSES_MS[0]), 1);
}

#[test]
fn asking_again_does_not_wait_and_starts_the_pauses_over() {
    let mut app = started();
    for pause in &PAUSES_MS[..3] {
        refuse(&mut app, "unavailable");
        assert_eq!(wait(&mut app, *pause), 1);
    }
    refuse(&mut app, "unavailable");
    let effects = app.handle(Input::Activate { id: "retry".into() });
    assert_eq!(opens(&effects), 1);
    refuse(&mut app, "unavailable");
    assert_eq!(wait(&mut app, PAUSES_MS[0]), 1);
}

#[test]
fn what_somebody_has_to_change_first_is_not_asked_again() {
    for reason in [
        "ungranted",
        "policy: x",
        "identity_locked",
        "session",
        "agent_outdated",
    ] {
        let mut app = started();
        refuse(&mut app, reason);
        assert_eq!(wait(&mut app, 60_000), 0, "{reason}");
    }
}
