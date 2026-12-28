//! The live tree's own buttons, in a low row between the tree and the footer.

use sw_graph::{DrawOp, RegionRole};

use crate::composer::Footer;
use crate::ctx::AppTheme;
use crate::fit::FitParams;
use crate::painter::TextMeasure;
use crate::panel::Notes;
use crate::screen::NextAction;

/// What the live tree offers.
pub fn live_actions(notes: &Notes, talk: bool) -> Vec<NextAction> {
    let notes = !matches!(notes, Notes::Closed);
    [
        (NextAction::FindTask, true),
        (NextAction::OpenNotes, notes),
        (NextAction::OpenTalk, talk),
    ]
    .into_iter()
    .filter_map(|(action, offered)| offered.then_some(action))
    .collect()
}

/// The buttons take at most one part in this many of the pane: on a lower one the tree has it
/// all, and Enter still opens the first of them.
const BAR_SHARE: f32 = 8.0;

/// A low row of buttons whose bottom is a margin above `bottom`.
pub fn bar(
    actions: &[NextAction],
    theme: &AppTheme,
    bottom: f32,
    fit: &FitParams,
    measure: &dyn TextMeasure,
) -> Footer {
    let none = Footer {
        ops: Vec::new(),
        top: bottom,
    };
    let px = theme.graph.label_size.max(fit.label_min_px);
    let h = fit.region_min.1.max(fit.label_row(px) + 2.0 * fit.card_pad);
    let top = bottom - theme.margin / 2.0 - h;
    if (bottom - top) * BAR_SHARE > bottom {
        return none;
    }
    let mut x = theme.margin;
    let mut ops = Vec::new();
    for action in actions {
        let w = measure.width(action.label(), px) + 2.0 * fit.card_pad;
        ops.push(DrawOp::FillRect {
            x,
            y: top,
            w,
            h,
            color: theme.button,
        });
        ops.push(DrawOp::FillText {
            x: x + fit.card_pad,
            y: top + (h + px) / 2.0 - px * fit.label_descent_em / 2.0,
            text: action.label().to_owned(),
            size: px,
            color: theme.button_text,
        });
        ops.push(DrawOp::Region {
            id: action.id().to_owned(),
            x,
            y: top,
            w,
            h,
            label: action.label().to_owned(),
            role: RegionRole::Button,
        });
        x += w + theme.margin / 2.0;
    }
    Footer { ops, top }
}
