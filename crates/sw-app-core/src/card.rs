//! What a point says in its box. A session's box leads with how far it got, in the larger
//! size; every other box holds the name, wrapped, and what the point is on a line of its own. A
//! text too long for the room left ends in an ellipsis.

use sw_graph::DrawOp;
use sw_view::{Kind, ViewNode};

use crate::board::heading;
use crate::fit::{FitParams, truncate};
use crate::painter::TextMeasure;
use crate::painter::contrast::legible;
use crate::wrap::wrap;

/// `sw-mcp` writes a line as facts between these; the first is how far the work got.
const FACTS: &str = " · ";

/// A session as its heading, its first fact large, and the rest; `None` when that does not fit
/// `inner` × `height`.
fn session(
    node: &ViewNode,
    px: f32,
    (inner, height): (f32, f32),
    p: &FitParams,
    text: &dyn TextMeasure,
) -> Option<Vec<(String, f32)>> {
    if node.kind != Kind::Progress {
        return None;
    }
    let (lead, rest) = node.detail.split_once(FACTS).unwrap_or((&node.detail, ""));
    let mut said = vec![(truncate(&heading(node), inner, px, text)?, px)];
    said.push((lead.to_owned(), p.lead_px));
    said.extend(truncate(rest, inner, px, text).map(|r| (r, px)));
    said.retain(|(line, _)| !line.is_empty());
    let tall: f32 = said.iter().map(|(_, px)| p.label_row(*px)).sum();
    (text.width(lead, p.lead_px) <= inner && tall <= height).then_some(said)
}

/// The name on as many rows as there is room for, then what the point is.
fn plain(
    node: &ViewNode,
    px: f32,
    (inner, height): (f32, f32),
    p: &FitParams,
    text: &dyn TextMeasure,
) -> Vec<(String, f32)> {
    let room = (height / p.label_row(px)).max(0.0) as usize;
    if room == 0 {
        return Vec::new();
    }
    let detail = (room > 1)
        .then(|| truncate(&node.detail, inner, px, text))
        .flatten();
    let names = room - usize::from(detail.is_some());
    let mut said = wrap(&heading(node), px, inner, text);
    if said.len() > names {
        let rest = said.split_off(names - 1).join(" ");
        said.extend(truncate(&rest, inner, px, text));
    }
    said.extend(detail);
    said.into_iter().map(|line| (line, px)).collect()
}

/// The lines of `node` in the box `[x, y, w, h]` filled with `fill`, from the middle out: none
/// when not even one fits.
pub fn lines(
    node: &ViewNode,
    [x, y, w, h]: [f32; 4],
    (px, color, fill): (f32, u32, u32),
    p: &FitParams,
    text: &dyn TextMeasure,
) -> Vec<DrawOp> {
    let room = (w - 2.0 * p.card_pad, h - 2.0 * p.card_pad);
    if room.0 <= 0.0 {
        return Vec::new();
    }
    let said = session(node, px, room, p, text).unwrap_or_else(|| plain(node, px, room, p, text));
    let tall: f32 = said.iter().map(|(_, px)| p.label_row(*px)).sum();
    let mut top = y + (h - tall) / 2.0;
    let mut ops = Vec::with_capacity(said.len());
    for (line, size) in said {
        ops.push(DrawOp::FillText {
            x: x + p.card_pad,
            y: top + size,
            text: line,
            size,
            color: legible(color, fill),
        });
        top += p.label_row(size);
    }
    ops
}
