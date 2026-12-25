//! Which repository and branch an agent stands in, read from git. A remote's user name or
//! token never leaves this module: only [`repo_key`]'s `host/owner/name` does.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use sw_model::work::repo_key;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    pub root: PathBuf,
    /// `host/owner/name`, or `local/<directory>` for a repository without a remote.
    pub repo: String,
    pub branch: Option<String>,
}

fn git(dir: &Path, args: &[&str]) -> Result<Option<String>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("running git: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok((out.status.success() && !text.is_empty()).then_some(text))
}

/// Reads the checkout holding `dir`.
pub fn read(dir: &Path) -> Result<Checkout, String> {
    let root = git(dir, &["rev-parse", "--show-toplevel"])?
        .map(PathBuf::from)
        .ok_or_else(|| format!("{} is not inside a git repository", dir.display()))?;
    let remote = git(dir, &["remote", "get-url", "origin"])?;
    let repo = match remote.as_deref().and_then(repo_key) {
        Some(key) => key,
        None => {
            let name = root.file_name().ok_or("the repository has no name")?;
            format!("local/{}", name.to_string_lossy()).to_lowercase()
        }
    };
    let branch = git(dir, &["branch", "--show-current"])?;
    Ok(Checkout { root, repo, branch })
}

/// `file` as a path from the repository's root, as every Device writes it. A relative path is
/// taken from the root already.
pub fn from_root(root: &Path, file: &str) -> Result<String, String> {
    let path = Path::new(file);
    // On Windows `/a` and `C:a` are not absolute, and are no paths from the root either.
    let starts = path.components().next();
    let relative = if matches!(starts, Some(Component::RootDir | Component::Prefix(_))) {
        path.strip_prefix(root)
            .map_err(|_| format!("{file} is outside {}", root.display()))?
    } else {
        path
    };
    Ok(relative.to_string_lossy().replace('\\', "/"))
}
