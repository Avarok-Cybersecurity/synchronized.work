//! Which way, if any, text gets from here to the clipboard of the computer the person sits at.
//! Pure: what surrounds the process arrives as [`Around`].

use data_encoding::BASE64;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Multiplexer {
    #[default]
    None,
    /// tmux, its version, and what it knows of the terminal it is shown in
    /// (`#{client_termfeatures}`; empty when it does not say).
    Tmux {
        version: (u32, u32),
        features: String,
    },
    Screen,
}

/// What surrounds this process.
#[derive(Debug, Clone, Default)]
pub struct Around {
    pub term: String,
    pub term_program: String,
    pub multiplexer: Multiplexer,
    /// The person came over SSH.
    pub ssh: bool,
    pub macos: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// This Mac's own clipboard, for the person sitting at it.
    Pbcopy,
    /// `tmux load-buffer -w`: tmux hands it to the terminal it is shown in.
    TmuxBuffer,
    /// OSC 52 wrapped for a tmux from before 3.2 to pass on.
    TmuxPassthrough,
    Osc52,
    /// It cannot work, and why.
    No(&'static str),
}

pub fn route(a: &Around) -> Route {
    if a.macos && !a.ssh {
        return Route::Pbcopy;
    }
    match &a.multiplexer {
        // `load-buffer -w` came with tmux 3.2, and works whatever `set-clipboard` is.
        Multiplexer::Tmux { version, features } if *version >= (3, 2) => {
            if features.split(',').any(|f| f == "clipboard") {
                Route::TmuxBuffer
            } else {
                Route::No("tmux says the terminal it is shown in takes no clipboard")
            }
        }
        Multiplexer::Tmux { .. } => Route::TmuxPassthrough,
        Multiplexer::Screen => Route::No("screen does not pass a clipboard on"),
        Multiplexer::None if matches!(a.term.as_str(), "" | "dumb" | "linux") => {
            Route::No("this terminal has no clipboard")
        }
        Multiplexer::None if a.term_program == "Apple_Terminal" => {
            Route::No("Terminal.app does not let programs set the clipboard")
        }
        Multiplexer::None => Route::Osc52,
    }
}

/// "Put this on the clipboard", as terminals understand it.
pub fn osc52(text: &str) -> String {
    format!("\u{1b}]52;c;{}\u{7}", BASE64.encode(text.as_bytes()))
}

/// `sequence` for the terminal around a tmux that passes it on.
pub fn tmux_passthrough(sequence: &str) -> String {
    let doubled = sequence.replace('\u{1b}', "\u{1b}\u{1b}");
    format!("\u{1b}Ptmux;{doubled}\u{1b}\\")
}
