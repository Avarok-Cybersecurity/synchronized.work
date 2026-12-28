//! What an agent is working on right now, and whether two agents are about to collide. Pure:
//! `sw-mcp` reads the checkout and carries announcements; every "do these overlap" decision,
//! before starting and when somebody else starts, is [`overlap`].

use std::collections::BTreeSet;

/// Size limits of an announcement (SSOT for every party).
pub mod work_limits {
    pub const AGENT_BYTES: usize = 100;
    pub const REPO_BYTES: usize = 200;
    pub const BRANCH_BYTES: usize = 200;
    pub const FILES: usize = 64;
    pub const FILE_BYTES: usize = 300;
    pub const SUMMARY_BYTES: usize = 280;
}

/// One agent's work in one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// Names the agent session on its Device; unique there.
    pub agent: String,
    /// [`repo_key`] of the checkout, so two clones of one repository compare equal.
    pub repo: String,
    pub branch: Option<String>,
    /// Paths from the repository's root: files, directories, or globs (read as the directory
    /// before the first wildcard). Empty: the agent did not say.
    pub files: Vec<String>,
    pub summary: String,
}

/// How close two agents' work is, closest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Closeness {
    /// They name the same file, or one names a directory holding the other's file.
    Files,
    /// The same branch of the same repository, but no file in common that either named.
    Branch,
    /// The same repository.
    Repo,
}

impl Closeness {
    pub fn name(self) -> &'static str {
        match self {
            Self::Files => "same_files",
            Self::Branch => "same_branch",
            Self::Repo => "same_repo",
        }
    }

    /// Whether to stop and settle it before editing: two agents in one repository, on
    /// different branches and files, are ordinary parallel work.
    pub fn collides(self) -> bool {
        self != Self::Repo
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    pub closeness: Closeness,
    /// The paths in common, the more specific of each pair.
    pub files: Vec<String>,
}

/// Whether `other` touches what `mine` does; `None` in another repository.
pub fn overlap(mine: &Work, other: &Work) -> Option<Overlap> {
    if mine.repo != other.repo {
        return None;
    }
    let mut files = BTreeSet::new();
    for a in &mine.files {
        for b in &other.files {
            files.extend(shared(a, b));
        }
    }
    let closeness = if !files.is_empty() {
        Closeness::Files
    } else if mine.branch.is_some() && mine.branch == other.branch {
        Closeness::Branch
    } else {
        Closeness::Repo
    };
    Some(Overlap {
        closeness,
        files: files.into_iter().collect(),
    })
}

/// The path's literal segments: up to its first wildcard, without `.` and empty segments.
fn segments(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .take_while(|s| !s.contains(['*', '?', '[', '{']))
        .filter(|s| !s.is_empty() && *s != ".")
        .collect()
}

/// The more specific of two paths if one contains the other. An empty path is the whole
/// repository.
fn shared(a: &str, b: &str) -> Option<String> {
    let (x, y) = (segments(a), segments(b));
    let (short, long) = if x.len() <= y.len() { (x, y) } else { (y, x) };
    long.starts_with(&short).then(|| {
        if long.is_empty() {
            ".".to_owned()
        } else {
            long.join("/")
        }
    })
}

/// `host/owner/name`, lowercase, from any spelling of a git remote: `https://`, `ssh://` or
/// `git@host:path`, with or without `.git`. User names, passwords and ports are dropped, so a
/// token in a remote never leaves the machine. `None` for a path or anything else.
pub fn repo_key(remote: &str) -> Option<String> {
    let remote = remote.trim();
    let (authority, path) = match remote.split_once("://") {
        Some((scheme, rest)) if scheme != "file" => rest.split_once('/')?,
        Some(_) => return None,
        None => {
            let (host, path) = remote.split_once(':')?;
            // `C:\repo` and `./a:b` are paths, not `host:path`.
            if host.len() < 2 || host.contains(['/', '\\']) {
                return None;
            }
            (host, path)
        }
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split_once(':').map_or(host, |(h, _)| h);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if host.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("{host}/{path}").to_lowercase())
}
