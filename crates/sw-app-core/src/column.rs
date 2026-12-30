//! One column of text, a field and buttons, wrapped to the pane: what every screen that is not
//! the tree is made of.

use sw_graph::{DrawOp, RegionRole};

use crate::ctx::{AppTheme, Size};
use crate::painter::TextMeasure;
use crate::screen::NextAction;
use crate::screens::inner_width;
use crate::wrap::wrap;

pub(crate) struct Column<'t> {
    pub theme: &'t AppTheme,
    measure: &'t dyn TextMeasure,
    /// The pane's width inside its margins.
    pub width: f32,
    pub ops: Vec<DrawOp>,
    /// The bottom of what is drawn so far.
    pub y: f32,
}

impl<'t> Column<'t> {
    pub fn new(theme: &'t AppTheme, size: Size, measure: &'t dyn TextMeasure) -> Self {
        Self {
            theme,
            measure,
            width: inner_width(theme, size),
            ops: vec![DrawOp::Clear {
                color: theme.graph.background,
            }],
            y: theme.margin,
        }
    }

    pub fn text(&mut self, text: &str, px: f32, color: u32) {
        for line in wrap(text, px, self.width, self.measure) {
            self.y += px.max(self.theme.line_height);
            self.ops.push(DrawOp::FillText {
                x: self.theme.margin,
                y: self.y,
                text: line,
                size: px,
                color,
            });
        }
    }

    pub fn lines<S: AsRef<str>>(&mut self, lines: &[S], color: u32) {
        for line in lines {
            self.text(line.as_ref(), self.theme.body_px, color);
        }
    }

    /// A box with what was typed, a row each, named `label` as a whole.
    pub fn field(&mut self, id: &str, label: String, rows: &[String], w: f32) {
        let t = self.theme;
        let more = rows.len().saturating_sub(1) as f32 * t.line_height;
        let h = t.button_size.1 + more;
        self.y += t.line_height / 2.0;
        let (x, y) = (t.margin, self.y);
        self.ops.push(DrawOp::FillRect {
            x,
            y,
            w,
            h,
            color: t.field,
        });
        self.ops.push(DrawOp::StrokeRect {
            x,
            y,
            w,
            h,
            line_width: t.graph.edge_width,
            color: t.muted,
        });
        for (i, row) in rows.iter().enumerate() {
            self.ops.push(DrawOp::FillText {
                x: x + t.body_px / 2.0,
                y: y + (t.button_size.1 + t.body_px) / 2.0 + i as f32 * t.line_height,
                text: row.clone(),
                size: t.body_px,
                color: t.text,
            });
        }
        self.ops.push(DrawOp::Region {
            id: id.into(),
            x,
            y,
            w,
            h,
            label,
            role: RegionRole::Group,
        });
        self.y += h;
    }

    /// One row while they fit, then the next row; each as wide as its label needs.
    pub fn buttons(&mut self, actions: &[NextAction]) {
        let t = self.theme;
        let h = t.button_size.1;
        let (mut x, mut y) = (t.margin, self.y + t.line_height);
        for action in actions {
            let label = self.measure.width(action.label(), t.body_px) + t.body_px;
            let w = t.button_size.0.max(label).min(self.width);
            if x > t.margin && x + w > t.margin + self.width {
                (x, y) = (t.margin, y + h + t.margin);
            }
            self.ops.push(DrawOp::FillRect {
                x,
                y,
                w,
                h,
                color: t.button,
            });
            self.ops.push(DrawOp::FillText {
                x: x + t.body_px / 2.0,
                y: y + (h + t.body_px) / 2.0,
                text: action.label().to_owned(),
                size: t.body_px,
                color: t.button_text,
            });
            self.ops.push(DrawOp::Region {
                id: action.id().to_owned(),
                x,
                y,
                w,
                h,
                label: action.label().to_owned(),
                role: RegionRole::Button,
            });
            x += w + t.margin;
        }
        self.y = y + h;
    }
}
