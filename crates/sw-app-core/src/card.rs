//! What a point says besides its shape: its name and, on a line of its own, its state. In a box
//! the lines are wrapped to the box; a name too long for the lines left ends in an ellipsis.

use sw_graph::DrawOp;
use sw_view::{Kind, ViewNode};

use crate::fit::{FitParams, truncate};
use crate::painter::TextMeasure;
use crate::painter::contrast::legible;
use crate::wrap::wrap;

/// The line under the name: the lane for a line of progress, else what the point is.
pub fn second(node: &ViewNode) -> &str {
    match (node.kind, &node.state) {
        (Kind::Progress, Some(lane)) => lane,
        _ => &node.detail,
    }
}

/// The lines of `node` in the box `[x, y, w, h]` filled with `fill`: none when not even one
/// line fits, or when the box is too narrow for any of the name.
pub fn lines(
    node: &ViewNode,
    [x, y, w, h]: [f32; 4],
    (px, color, fill): (f32, u32, u32),
    p: &FitParams,
    text: &dyn TextMeasure,
) -> Vec<DrawOp> {
    let (row, inner) = (p.label_row(px), w - 2.0 * p.card_pad);
    let room = ((h - 2.0 * p.card_pad) / row).max(0.0) as usize;
    if room == 0 || inner <= 0.0 {
        return Vec::new();
    }
    let state = (room > 1)
        .then(|| truncate(second(node), inner, px, text))
        .flatten();
    let names = room - usize::from(state.is_some());
    let mut said = wrap(&node.label, px, inner, text);
    if said.len() > names {
        let rest = said.split_off(names - 1).join(" ");
        said.extend(truncate(&rest, inner, px, text));
    }
    said.extend(state);
    let top = y + (h - said.len() as f32 * row) / 2.0;
    said.into_iter()
        .enumerate()
        .map(|(i, line)| DrawOp::FillText {
            x: x + p.card_pad,
            y: top + i as f32 * row + px,
            text: line,
            size: px,
            color: legible(color, fill),
        })
        .collect()
}
