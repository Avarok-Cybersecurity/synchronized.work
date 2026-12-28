//! The guard of every test that runs `setup`: no coding agent of whoever runs the tests is
//! started or changed, only stand-ins the test made itself.
#![allow(dead_code)]

use std::path::Path;

use sw_mcp::setup_agents::Agent;
use sw_mcp::setup_agents_host::Place;

/// Fails if `place` finds an agent's command that is not in `dir`, or a home that is not the
/// test's own.
pub fn only_stand_ins(place: &Place, dir: &Path) {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let home = &place.home;
    assert!(
        home.starts_with(scratch),
        "{} is no home of a test's",
        home.display()
    );
    for agent in Agent::ALL {
        if let Some(p) = place.program(agent) {
            let file = p.file.display();
            assert!(
                p.file.starts_with(dir),
                "a real agent would be started: {file}"
            );
        }
    }
}
