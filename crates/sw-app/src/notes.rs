//! A Project's notes in a shared folder: a small file each, so two members writing at once
//! write two files and nothing has to be merged. The name holds the order and who wrote it.
//! Any member can write any file there, so what is read is bounded, cleaned and only shown.
//!
//! Over any folder: the App gives it the shared one, the tests one in memory.

use std::io::{ErrorKind, Result};

use citadel_app_data::fs::{Backend, Filesystem};
use sw_app_core::panel::{MAX_TYPED, Note};

/// The newest this many are read: more than a pane shows, and what the host's call rate allows.
pub const KEPT: usize = 20;
/// A note's text is at most this long in UTF-8; a longer file is not one of ours.
const MAX_BYTES: u64 = 4 * MAX_TYPED as u64;
/// Members who write at the same moment, offline or on two devices, take the same number.
const TRIES: u64 = 8;

/// `notes/<project>`, with the project's id made one plain name.
fn folder_of(project: &str) -> String {
    format!("notes/{}", plain(project))
}

/// `name` with only what a file name may hold everywhere.
fn plain(name: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let name: String = name.chars().take(64).collect();
    name.chars()
        .map(|c| if safe(c) { c } else { '_' })
        .collect()
}

/// `<number> <who>` of `<number> <who>.md`.
fn parts(file: &str) -> Option<(u64, &str)> {
    let (number, who) = file.strip_suffix(".md")?.split_once(' ')?;
    Some((number.parse().ok()?, who))
}

/// One line, without what would hide or reorder the text around it.
fn clean(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let shown = |c: char| if c.is_control() { ' ' } else { c };
    let text = text.chars().filter(|c| !turns(*c)).map(shown);
    text.take(MAX_TYPED).collect()
}

/// The names in the Project's folder, by number.
async fn numbered(folder: &impl Backend, project: &str) -> Result<Vec<(u64, String)>> {
    let entries = match folder.read_dir(folder_of(project)).await {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if let Some((number, _)) = parts(&name) {
            names.push((number, name));
        }
    }
    names.sort();
    Ok(names)
}

/// The Project's newest notes, oldest first.
pub async fn list(folder: &impl Backend, project: &str) -> Result<Vec<Note>> {
    let names = numbered(folder, project).await?;
    let mut notes = Vec::new();
    for (_, name) in &names[names.len().saturating_sub(KEPT)..] {
        let path = format!("{}/{name}", folder_of(project));
        let bytes = match folder.metadata(&path).await {
            Ok(m) if m.is_file() && m.len() <= MAX_BYTES => folder.read(&path).await,
            Ok(_) => continue,
            Err(e) => Err(e),
        };
        match bytes {
            Ok(bytes) => notes.push(Note {
                from: clean(parts(name).map_or("", |(_, who)| who)),
                text: clean(&String::from_utf8_lossy(&bytes)),
            }),
            // Another member removed it since the folder was listed.
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(notes)
}

/// Writes `text` as `me`'s, after every note there is.
pub async fn add(folder: &impl Backend, project: &str, me: &str, text: &str) -> Result<()> {
    folder.create_dir_all(folder_of(project)).await?;
    let last = numbered(folder, project)
        .await?
        .last()
        .map_or(0, |(n, _)| *n);
    for next in 1..=TRIES {
        let number = last.checked_add(next).ok_or(ErrorKind::StorageFull)?;
        let path = format!("{}/{number:06} {}.md", folder_of(project), plain(me));
        if !folder.exists(&path).await? {
            return folder.write(&path, text).await;
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}
