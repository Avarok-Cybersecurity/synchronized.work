#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! A Device that was away learns, the moment it connects, who is in each of its projects now.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::space::own_space;

#[test]
fn a_device_that_was_away_is_told_of_the_machine_added_meanwhile() {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    w.node.disconnected(101);
    assert!(directories(&w.enrol(5)).iter().all(|(to, _, _)| *to != 101));
    let told = directories(&w.online(101));
    assert!(told.contains(&(101, own, 2)), "{told:?}");
    assert!(told.contains(&(101, "p".into(), 4)), "{told:?}");
    let stranger = directories(&w.online(104));
    assert!(
        stranger.iter().all(|(_, p, _)| p != "p"),
        "control: {stranger:?}"
    );
}
