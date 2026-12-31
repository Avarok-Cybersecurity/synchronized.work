//! What a board says of repositories this user does not share with its project: kept, because a
//! Device repeats an unchanged board only now and then, and never shown.

use super::{Board, WorkState};

/// At most this many boards keep what is not shared, the newest: with a board's own limit
/// (`board_limits::TEXT_BYTES`), under 1 MiB in all.
pub const UNSHARED_BOARDS: usize = 64;

impl WorkState {
    /// Of other people, only what `shares` a repository with this user is shown. Asked again
    /// when that changes: a board that came before the link says what it said.
    pub fn show_shared(&mut self, project: &str, shares: impl Fn(&str) -> bool) {
        for (_, board) in self.boards.iter_mut().filter(|((of, _), _)| of == project) {
            board.items.append(&mut board.unshared);
            let all = std::mem::take(&mut board.items);
            (board.items, board.unshared) = all.into_iter().partition(|(w, _)| shares(&w.repo));
        }
        let keep = self.boards.values_mut().filter(|b| !b.unshared.is_empty());
        let mut keep: Vec<&mut Board> = keep.collect();
        keep.sort_by_key(|b| std::cmp::Reverse(b.iat));
        for old in keep.into_iter().skip(UNSHARED_BOARDS) {
            old.unshared = Vec::new();
        }
    }
}
