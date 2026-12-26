//! The tree as an indented list, for a pane it does not fit at full size: the same points in
//! the same order, one row each, so a narrow pane still reads whole names and states. Rows
//! take two lines of text while they all fit, else one; `None` when not even that fits.

use sw_graph::{DrawOp, NodeKind, RegionRole};
use sw_view::{ViewGraph, ViewNode};

use crate::card::second;
use crate::ctx::AppTheme;
use crate::fit::{Area, FitParams, truncate};
use crate::painter::TextMeasure;

struct Row<'a> {
    node: &'a ViewNode,
    /// The left edge of its mark.
    x: f32,
    parent: Option<usize>,
}

fn rows<'a>(graph: &'a ViewGraph, area: Area, indent: f32) -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = Vec::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        let parent = node
            .parent
            .as_ref()
            .and_then(|id| rows.iter().position(|r| r.node.id == *id));
        let x = parent.map_or(area.x, |p| rows[p].x + indent);
        rows.push(Row { node, x, parent });
    }
    rows
}

/// The outline of `graph` in `area`, from its top.
pub fn ops(
    graph: &ViewGraph,
    theme: &AppTheme,
    area: Area,
    p: &FitParams,
    text: &dyn TextMeasure,
) -> Option<Vec<DrawOp>> {
    let px = theme.graph.label_size.max(p.label_min_px);
    let line = p.label_row(px);
    let height = |lines: f32| (lines * line + 2.0 * p.card_pad).max(p.region_min.1);
    let two = height(2.0);
    let fits = |h: f32| h * graph.nodes.len() as f32 <= area.h;
    let h = [two, height(1.0)].into_iter().find(|h| fits(*h))?;
    // A mark is as wide as a line is high, and text starts one mark further in.
    let mark = px;
    let rows = rows(graph, area, mark + p.card_pad / 2.0);
    let mid = |i: usize| area.y + (i as f32 + 0.5) * h;
    let mut out = vec![DrawOp::Clear {
        color: theme.graph.background,
    }];
    for (i, row) in rows.iter().enumerate() {
        let Some(at) = row.parent else { continue };
        let (x, y) = (rows[at].x + mark / 2.0, mid(i));
        for (x1, y1, x2, y2) in [(x, mid(at), x, y), (x, y, row.x, y)] {
            out.push(DrawOp::Line {
                x1,
                y1,
                x2,
                y2,
                line_width: theme.graph.edge_width,
                color: theme.graph.edge,
            });
        }
    }
    for (i, row) in rows.iter().enumerate() {
        out.push(shape(
            row,
            mid(i),
            mark,
            theme.graph.fill(row.node.kind.into()),
        ));
        let x = row.x + mark + p.card_pad;
        let room = area.x + area.w - x;
        let mut say = |words: Option<String>, x: f32, y: f32, color: u32| {
            out.extend(words.map(|text| DrawOp::FillText {
                x,
                y,
                text,
                size: px,
                color,
            }));
        };
        let state = truncate(second(row.node), room, px, text);
        if h == two {
            let top = mid(i) - line;
            let name = truncate(&row.node.label, room, px, text);
            say(name, x, top + px, theme.graph.label);
            say(state, x, top + line + px, theme.muted);
        } else {
            let y = mid(i) - line / 2.0 + px;
            let apart = state.as_ref().map_or(0.0, |s| text.width(s, px) + px);
            let name = truncate(&row.node.label, room - apart, px, text);
            let after = name.as_ref().map_or(0.0, |n| text.width(n, px) + px);
            say(name, x, y, theme.graph.label);
            say(state, x + after, y, theme.muted);
        }
        out.push(DrawOp::Region {
            id: row.node.id.clone(),
            x: area.x,
            y: mid(i) - h / 2.0,
            w: area.w,
            h,
            label: row.node.label.clone(),
            role: RegionRole::Button,
        });
    }
    Some(out)
}

fn shape(row: &Row<'_>, mid: f32, mark: f32, color: u32) -> DrawOp {
    let r = mark / 2.0;
    if NodeKind::from(row.node.kind).is_round() {
        DrawOp::FillCircle {
            cx: row.x + r,
            cy: mid,
            r,
            color,
        }
    } else {
        DrawOp::FillRect {
            x: row.x,
            y: mid - r,
            w: mark,
            h: mark,
            color,
        }
    }
}
