//! The screens that are not the live tree, as `sw-graph` draw lists like the tree itself: a
//! title, paragraphs wrapped to the pane, and one `Region` button per next action, so every
//! action is reachable by keyboard and screen reader on a CW-5 host (and by pointer
//! hit-testing on an ABI-1 host). Buttons go on as many rows as the pane needs.

use sw_graph::DrawOp;

use crate::column::Column;
use crate::copy;
use crate::ctx::{AppTheme, Size};
use crate::painter::TextMeasure;
use crate::screen::{EmptyReason, NextAction, Screen};

pub use crate::composer::{Composer, composer_footer};

pub(crate) fn inner_width(theme: &AppTheme, size: Size) -> f32 {
    (size.width - 2.0 * theme.margin).max(0.0)
}

/// The draw list of every screen but [`Screen::Live`] (an empty list for that one), laid out
/// with a button for each of `actions`, for a pane of `size` with the host's `measure`.
pub fn ops(
    screen: &Screen,
    actions: &[NextAction],
    theme: &AppTheme,
    size: Size,
    measure: &dyn TextMeasure,
) -> Vec<DrawOp> {
    let mut c = Column::new(theme, size, measure);
    let (title, lines, color): (&str, Vec<String>, u32) = match screen {
        Screen::Live => return Vec::new(),
        Screen::Connecting => (
            copy::CONNECTING_TITLE,
            own(copy::CONNECTING_BODY),
            theme.muted,
        ),
        Screen::NeedsLink(_) => (copy::LINK_TITLE, own(copy::LINK_BODY), theme.muted),
        Screen::Empty(EmptyReason::NoProject) => (
            copy::EMPTY_NO_PROJECT_TITLE,
            own(copy::EMPTY_NO_PROJECT_BODY),
            theme.muted,
        ),
        Screen::Empty(EmptyReason::SignedIn) => (
            copy::EMPTY_SIGNED_IN_TITLE,
            own(copy::EMPTY_SIGNED_IN_BODY),
            theme.muted,
        ),
        Screen::Empty(EmptyReason::NothingYet) => (
            copy::EMPTY_NOTHING_TITLE,
            own(copy::EMPTY_NOTHING_BODY),
            theme.muted,
        ),
        Screen::Error(e) => (
            e.title(),
            e.lines(),
            if e.is_failure() {
                theme.error
            } else {
                theme.muted
            },
        ),
    };
    c.text(title, theme.title_px, theme.text);
    c.lines(&lines, color);
    if let Screen::NeedsLink(link) = screen {
        let code: String = (0..sw_protocol::payload::Link::CODE_LEN)
            .map(|i| link.entry.code().chars().nth(i).unwrap_or('_'))
            .collect();
        let label = format!("{}: {}", copy::LINK_FIELD_LABEL, link.entry.code());
        c.field("link-code", label, &[code], theme.button_size.0);
        if link.pending.is_some() {
            c.lines(&[copy::LINK_PENDING], theme.muted);
        } else if let Some(refused) = &link.refused {
            c.lines(&[copy::LINK_REFUSED], theme.error);
            if let Some(reason) = &refused.reason {
                c.lines(&[reason], theme.muted);
            }
        }
    }
    c.buttons(actions);
    c.ops
}

fn own(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|s| (*s).to_owned()).collect()
}
