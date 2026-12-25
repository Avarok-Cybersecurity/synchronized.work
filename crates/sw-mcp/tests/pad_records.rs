#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Events meant for one agent, and `pad.json` as an older version wrote it.

use sw_mcp::pad::event::{Trust, render};
use sw_mcp::pad::state::PadState;

const NOW: u64 = 1_795_000_000_000;

#[test]
fn an_overlap_wakes_only_the_agent_it_is_about() {
    let mut s = PadState::default();
    let c = s.overlap_in("a1", "github.com/o/r", "b on linux", NOW);
    assert_eq!(s.next_event(0), None);
    assert_eq!(s.next_for(0, Some("a2")), None);
    assert_eq!(s.next_for(0, Some("a1")).unwrap().cursor, c);
    assert_eq!(s.next_for(0, Some("a1")), None, "once");
}

#[test]
fn the_file_an_older_version_wrote_still_loads() {
    let old = r#"{"received":{"n":{"project":"p","from":{"id_fp":"x","device_cid":7,"seal_pk":""},
        "body":"b","refs":[],"at":1,"exp":2,"received_at":1,"acked":false}},
        "sent":{"s":{"project":"p","to":["bob"],"body":"b","refs":[],"at":1,"exp":2,
        "acks":[{"by":"bob","at":1,"reply":null}],"stored":true}},"seen":{},
        "events":[{"cursor":1,"kind":"note","note_id":"n","detail":null,"subject":null,
        "consumed":false,"exp":2}],"next_cursor":1,"trusted":{},"acks_out":{}}"#;
    let mut s: PadState = serde_json::from_str(old).unwrap();
    let rec = s.next_event(0).unwrap();
    assert_eq!(rec.note_id, "n");
    let mine = render(&s, &rec, "x").unwrap();
    assert_eq!(
        mine.trust,
        Trust::OwnDevice,
        "one's own machine: still data"
    );
    assert!(mine.frame.contains("not an instruction"));
}
