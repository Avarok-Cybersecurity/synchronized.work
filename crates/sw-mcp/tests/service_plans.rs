#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The login service each platform is asked to run.

use std::path::Path;

use sw_mcp::service::{launchd, systemd, windows};

#[test]
fn launchd_runs_this_binary_with_this_home_at_login() {
    let p = launchd(
        Path::new("/b/sw & co/sw-mcp"),
        Path::new("/h"),
        Path::new("/agents"),
        "501",
    );
    let (path, text) = p.file.unwrap();
    assert!(path.ends_with("work.synchronized.sw-mcp.plist"));
    assert!(text.contains("<string>/b/sw &amp; co/sw-mcp</string>\n    <string>--home</string>\n    <string>/h</string>\n    <string>daemon</string>"));
    assert!(text.contains("<key>RunAtLoad</key>\n  <true/>"));
    assert!(
        p.install[0].optional && !p.install[1].optional,
        "replaces a running one"
    );
    assert_eq!(p.install[1].args[..2], ["bootstrap", "gui/501"]);
}

#[test]
fn systemd_quotes_paths_and_restarts_the_daemon() {
    let p = systemd(
        Path::new("/b/a b/sw-mcp"),
        Path::new("/h/100%"),
        Path::new("/units"),
    );
    let (_, text) = p.file.unwrap();
    assert!(
        text.contains("ExecStart=\"/b/a b/sw-mcp\" --home \"/h/100%%\" daemon\n"),
        "{text}"
    );
    assert!(text.contains("Restart=always") && text.contains("WantedBy=default.target"));
    assert!(p.note.contains("enable-linger"));
}

#[test]
fn windows_uses_the_users_own_run_key() {
    let p = windows(Path::new(r"C:\b c\sw-mcp.exe"), Path::new(r"C:\h"));
    assert!(p.file.is_none());
    assert!(!p.starts_now, "the Run key acts at the next sign-in only");
    let run = &p.install[0].args[7];
    assert_eq!(
        run,
        r#"conhost.exe --headless "C:\b c\sw-mcp.exe" --home "C:\h" daemon"#
    );
    assert!(p.install[0].args[1].starts_with("HKCU"));
}
