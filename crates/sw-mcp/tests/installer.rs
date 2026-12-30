#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design
#![cfg(unix)]

//! `site/public/install.sh` on a link that drops: it says so, installs nothing, and a copy of it
//! that arrived in part does nothing at all.

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const INSTALLER: &str = include_str!("../../../site/public/install.sh");

/// A home, and a `curl` that notes how it was called and fails as on a dropped link. Justified:
/// the real one would reach the network.
fn machine(name: &str) -> PathBuf {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("installer-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let curl = bin.join("curl");
    let calls = home.join("calls");
    let script = format!("#!/bin/sh\necho \"$*\" >> {}\nexit 18\n", calls.display());
    std::fs::write(&curl, script).unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    home
}

fn install(home: &Path, script: &str) -> Output {
    let mut sh = Command::new("/bin/sh")
        .env_clear()
        .env("HOME", home)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A shell that already gave up reads no more: that is not the test's failure.
    let _ = sh.stdin.take().unwrap().write_all(script.as_bytes());
    sh.wait_with_output().unwrap()
}

#[test]
fn a_download_that_fails_or_stalls_is_named_and_installs_nothing() {
    let home = machine("dropped");
    let out = install(&home, INSTALLER);
    assert!(!out.status.success(), "so that setup does not start");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("Nothing was installed; run the same line again."),
        "{said}"
    );
    let calls = std::fs::read_to_string(home.join("calls")).unwrap();
    assert!(
        calls.contains("--speed-time 30"),
        "a quiet link ends too: {calls}"
    );
    assert!(!home.join(".local").exists() && !home.join(".synchronized").exists());
}

#[test]
fn an_installer_that_arrived_in_part_does_nothing() {
    let home = machine("cut");
    let whole = INSTALLER.trim_end().len();
    for cut in (0..whole).step_by(97).chain([whole - 1]) {
        install(&home, &INSTALLER[..cut]);
        assert!(
            !home.join("calls").exists(),
            "cut after {cut} bytes, it ran"
        );
    }
}
