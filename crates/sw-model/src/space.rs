//! A Person's private space: the project that is theirs alone, shared by their own Devices. It
//! is derived from the Person, never created or stored: its id is the fingerprint, its one
//! member is that Person, and nobody can be invited to it.

use crate::IdFp;

const PREFIX: &str = "own.";

/// The id of `person`'s private space.
pub fn own_space(person: &IdFp) -> String {
    format!("{PREFIX}{person}")
}

/// Whose private space `project` is, if it is one.
pub fn owner_of(project: &str) -> Option<IdFp> {
    IdFp::parse(project.strip_prefix(PREFIX)?).ok()
}

/// Whether `project` is an id only a private space may have.
pub fn is_reserved(project: &str) -> bool {
    project.starts_with(PREFIX)
}
