#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design
#![cfg(unix)]

//! What `sw-mcp setup` starts, in a shell that does not know where everything is.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use sw_mcp::programs::{agent, for_everyone, runtime_dir};

const HOME: &str = "/workspace";

fn found(path: &str, files: &[&str]) -> Option<(String, String)> {
    let is_file = |p: &Path| files.iter().any(|f| Path::new(f) == p);
    let path = Some(OsStr::new(path));
    let p = agent("claude", path, Path::new(HOME), &for_everyone(), is_file)?;
    let shown = |p: PathBuf| p.display().to_string();
    Some((shown(p.file), shown(p.typed)))
}

#[test]
fn claude_is_found_where_its_installers_put_it_although_path_lacks_it() {
    for file in [
        "/workspace/.local/bin/claude",
        "/workspace/.claude/local/claude",
        "/opt/homebrew/bin/claude",
        "/usr/local/bin/claude",
    ] {
        assert_eq!(
            found("/usr/bin:/bin", &[file]),
            Some((file.into(), file.into())),
            "{file}"
        );
    }
    assert_eq!(found("/usr/bin:/bin", &["/elsewhere/claude"]), None);
}

#[test]
fn the_one_on_path_comes_first_and_is_typed_by_its_name() {
    let files = ["/tools/claude", "/workspace/.local/bin/claude"];
    assert_eq!(
        found("/usr/bin:/tools", &files),
        Some(("/tools/claude".into(), "claude".into()))
    );
}

#[test]
fn the_service_manager_is_found_only_where_the_environment_names_none() {
    let mine = Some(PathBuf::from("/run/user/1001"));
    assert_eq!(runtime_dir(None, "1001", |_| true), mine);
    assert_eq!(runtime_dir(Some(OsStr::new("")), "1001", |_| true), mine);
    assert_eq!(runtime_dir(Some(OsStr::new("/x")), "1001", |_| true), None);
    assert_eq!(runtime_dir(None, "1001", |_| false), None);
}
