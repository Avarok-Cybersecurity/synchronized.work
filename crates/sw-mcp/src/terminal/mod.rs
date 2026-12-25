//! What the person at this terminal sees: plain lines, and, only where it is a real terminal, a
//! clickable link and a way to put it on the clipboard of the computer in front of them.

mod clipboard;
mod real;

pub use clipboard::{Around, Multiplexer, Route, osc52, route, tmux_passthrough};
pub use real::Stdio;

/// The terminal as the sign-in and the setup use it.
pub trait Terminal {
    /// Whether a person is reading: escape sequences and keys are for them alone.
    fn interactive(&self) -> bool;
    fn say(&mut self, line: &str);
    /// Prints `prompt` and reads one line; `None` once there is no more input.
    fn ask(&mut self, prompt: &str) -> Result<Option<String>, String>;
    /// Tries to put `text` on the person's clipboard, and answers with what it can promise.
    fn copy(&mut self, text: &str) -> String;
}

/// `url` as a link the terminal can open (OSC 8). One without support shows the text alone.
/// The id keeps the rows of a wrapped link one link.
pub fn hyperlink(url: &str) -> String {
    format!("\u{1b}]8;id=sw-sign-in;{url}\u{1b}\\{url}\u{1b}]8;;\u{1b}\\")
}
