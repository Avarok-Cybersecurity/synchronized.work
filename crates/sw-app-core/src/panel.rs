//! What the member opens in the tree's place: the search for a Task, and the Project's notes.
//! Both are a field to type in, over what it found or what is there. What others wrote is shown
//! as text and nothing else.

use sw_graph::{DrawOp, RegionRole};
use sw_model::search::Found;

use crate::column::Column;
use crate::copy;
use crate::ctx::{AppTheme, Size};
use crate::painter::TextMeasure;
use crate::screen::NextAction;
use crate::wrap::wrap;

/// What a field takes, in characters.
pub const MAX_TYPED: usize = 280;
/// Tasks asked for; what the pane has no room for is left out.
pub const MAX_FOUND: usize = 20;
/// What `canvas.Region` takes in a label.
const LABEL_CHARS: usize = crate::command::limits::REGION_LABEL_CHARS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Who wrote it, as its file says: a member can write any name there.
    pub from: String,
    pub text: String,
}

/// The Project's notes, from the shared folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notes {
    /// Not asked for: not granted, or no Project yet.
    Closed,
    Opening,
    Open(Vec<Note>),
    Failed(String),
}

impl Notes {
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    Find,
    Notes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    pub kind: PanelKind,
    pub typed: String,
    /// What the last search answered (`None` until one did).
    pub found: Option<Result<Vec<Found>, String>>,
    /// The search has not read every Task yet, so it may find more.
    pub reading: bool,
    pub saving: Saving,
}

/// The note in the field, which stays there until it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saving {
    No,
    Asked,
    Failed(String),
}

impl Panel {
    pub fn new(kind: PanelKind) -> Self {
        Self {
            kind,
            typed: String::new(),
            found: None,
            reading: false,
            saving: Saving::No,
        }
    }

    /// Takes `key` if it is one to type; returns whether the text changed.
    pub fn key(&mut self, key: &str) -> bool {
        if key == "Backspace" {
            return self.typed.pop().is_some();
        }
        let mut chars = key.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if !c.is_control() && self.typed.chars().count() < MAX_TYPED => {
                self.typed.push(c);
                true
            }
            _ => false,
        }
    }

    pub fn ops(
        &self,
        notes: &Notes,
        personal: bool,
        theme: &AppTheme,
        size: Size,
        measure: &dyn TextMeasure,
    ) -> Vec<DrawOp> {
        let (title, name, hint, actions): (_, _, _, &[NextAction]) = match self.kind {
            PanelKind::Find => (
                copy::FIND_TITLE,
                copy::FIND_FIELD_LABEL,
                copy::FIND_HINT,
                &[NextAction::ClosePanel],
            ),
            PanelKind::Notes => (
                copy::NOTES_TITLE,
                copy::NOTES_FIELD_LABEL,
                if personal {
                    copy::NOTES_HINT_PERSONAL
                } else {
                    copy::NOTES_HINT
                },
                &[NextAction::SaveNote, NextAction::ClosePanel],
            ),
        };
        let mut c = Column::new(theme, size, measure);
        c.text(title, theme.title_px, theme.text);
        c.lines(&[hint], theme.muted);
        let inner = c.width - theme.body_px;
        let mut rows = wrap(&self.typed, theme.body_px, inner, measure);
        if rows.is_empty() {
            rows.push(String::new());
        }
        c.field(
            "typed",
            clip(&format!("{name}: {}", self.typed)),
            &rows,
            c.width,
        );
        if let Saving::Failed(reason) = &self.saving {
            c.lines(&[copy::NOTE_NOT_SAVED, reason], theme.error);
        }
        c.buttons(actions);
        c.y += theme.line_height;
        match self.kind {
            PanelKind::Find => self.results(&mut c, size),
            PanelKind::Notes => list_notes(notes, &mut c, size),
        }
        c.ops
    }

    fn results(&self, c: &mut Column<'_>, size: Size) {
        let (muted, error) = (c.theme.muted, c.theme.error);
        if self.reading {
            c.lines(&[copy::FIND_READING], muted);
        }
        match &self.found {
            Some(Ok(found)) if self.reading && found.is_empty() => {}
            Some(Ok(found)) if found.is_empty() && !self.typed.trim().is_empty() => {
                c.lines(&[copy::FIND_NOTHING], muted);
            }
            Some(Ok(found)) => {
                for (i, f) in found.iter().enumerate() {
                    if !row(c, size, i, &f.title, &f.path.join(" › ")) {
                        break;
                    }
                }
            }
            Some(Err(reason)) => c.lines(&[copy::FIND_FAILED, reason], error),
            None => {}
        }
    }
}

/// The newest first: they are what the pane has room for.
fn list_notes(notes: &Notes, c: &mut Column<'_>, size: Size) {
    let (muted, error) = (c.theme.muted, c.theme.error);
    match notes {
        Notes::Closed | Notes::Opening => c.lines(&[copy::NOTES_OPENING], muted),
        Notes::Failed(reason) => c.lines(&[copy::NOTES_FAILED, reason], error),
        Notes::Open(notes) if notes.is_empty() => c.lines(&[copy::NOTES_NONE], muted),
        Notes::Open(notes) => {
            for (i, n) in notes.iter().rev().enumerate() {
                if !row(c, size, i, &n.text, &n.from) {
                    break;
                }
            }
        }
    }
}

fn clip(text: &str) -> String {
    text.chars().take(LABEL_CHARS).collect()
}

/// One entry of a list, if the pane still has the room for all of it.
fn row(c: &mut Column<'_>, size: Size, i: usize, text: &str, under: &str) -> bool {
    let (from, drawn) = (c.y, c.ops.len());
    let (color, muted) = (c.theme.text, c.theme.muted);
    c.lines(&[text], color);
    c.lines(&[under], muted);
    if c.y > size.height - c.theme.margin {
        c.ops.truncate(drawn);
        c.y = from;
        return false;
    }
    c.ops.push(DrawOp::Region {
        id: format!("row-{i}"),
        x: c.theme.margin,
        y: from,
        w: c.width,
        h: c.y - from + c.theme.body_px / 2.0,
        label: clip(&match under {
            "" => text.to_owned(),
            under => format!("{text}, {under}"),
        }),
        role: RegionRole::Group,
    });
    c.y += c.theme.line_height / 2.0;
    true
}
