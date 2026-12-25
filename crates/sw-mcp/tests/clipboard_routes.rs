#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Which way a link can reach the clipboard of the computer a person sits at, and when the
//! terminal has to say that it cannot.

use sw_mcp::terminal::{Around, Multiplexer, Route, hyperlink, osc52, route, tmux_passthrough};

fn ssh() -> Around {
    Around {
        term: "xterm-256color".into(),
        ssh: true,
        ..Around::default()
    }
}

fn tmux(version: (u32, u32), features: &str) -> Around {
    Around {
        term: "tmux-256color".into(),
        multiplexer: Multiplexer::Tmux {
            version,
            features: features.into(),
        },
        ..ssh()
    }
}

#[test]
fn a_person_at_their_own_mac_gets_its_clipboard_and_one_over_ssh_never_that_macs() {
    let at_the_mac = Around {
        macos: true,
        ssh: false,
        ..ssh()
    };
    assert_eq!(route(&at_the_mac), Route::Pbcopy);
    let over_ssh = Around {
        macos: true,
        ..ssh()
    };
    assert_eq!(route(&over_ssh), Route::Osc52);
}

#[test]
fn tmux_passes_it_on_only_when_its_terminal_takes_a_clipboard() {
    let takes = tmux((3, 4), "256,RGB,clipboard,title");
    assert_eq!(route(&takes), Route::TmuxBuffer);
    for features in ["", "256,RGB,title", "clipboards"] {
        assert!(
            matches!(route(&tmux((3, 4), features)), Route::No(_)),
            "{features:?}"
        );
    }
    assert_eq!(route(&tmux((3, 1), "")), Route::TmuxPassthrough);
}

#[test]
fn it_is_not_promised_where_it_cannot_work() {
    for term in ["", "dumb", "linux"] {
        let a = Around {
            term: term.into(),
            ..ssh()
        };
        assert!(matches!(route(&a), Route::No(_)), "{term:?}");
    }
    let screen = Around {
        multiplexer: Multiplexer::Screen,
        ..ssh()
    };
    assert!(matches!(route(&screen), Route::No(_)));
    let apple = Around {
        term_program: "Apple_Terminal".into(),
        ..ssh()
    };
    assert!(matches!(route(&apple), Route::No(_)));
}

#[test]
fn the_sequences_are_the_ones_terminals_know() {
    assert_eq!(osc52("hi"), "\u{1b}]52;c;aGk=\u{7}");
    assert_eq!(
        tmux_passthrough(&osc52("hi")),
        "\u{1b}Ptmux;\u{1b}\u{1b}]52;c;aGk=\u{7}\u{1b}\\"
    );
    let link = hyperlink("https://a.example/s#x");
    assert!(link.starts_with("\u{1b}]8;id=sw-sign-in;https://a.example/s#x\u{1b}\\https://"));
    assert!(link.ends_with("\u{1b}]8;;\u{1b}\\"), "the link ends");
}
