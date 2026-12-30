//! The search and the notes: opened in the tree's place, typed in, and closed again.

use sw_model::search::{Entry, Found};

use super::{App, Effect};
use crate::measure::HostText;
use crate::panel::{Notes, Panel, PanelKind, Saving};

impl<M: HostText> App<M> {
    pub fn panel(&self) -> Option<&Panel> {
        self.panel.as_ref()
    }

    pub fn notes(&self) -> &Notes {
        &self.notes
    }

    pub(super) fn open_panel(&mut self, kind: PanelKind) {
        self.panel = Some(Panel::new(kind));
        self.dirty = true;
    }

    pub(super) fn close_panel(&mut self) {
        self.panel = None;
        self.dirty = true;
    }

    pub(super) fn panel_key(&mut self, key: &str, out: &mut Vec<Effect>) {
        let Some(panel) = &mut self.panel else {
            return;
        };
        match (key, panel.kind) {
            ("Escape", _) => self.close_panel(),
            ("Enter", PanelKind::Notes) => self.save_note(out),
            // What is being saved is what was in the field when it was asked for.
            _ if panel.saving != Saving::Asked && panel.key(key) => {
                self.dirty = true;
                self.search_again(out);
            }
            _ => {}
        }
    }

    /// Asks for what the search field says, of the Tasks as they are now.
    pub(super) fn search_again(&mut self, out: &mut Vec<Effect>) {
        let (Some(panel), Some(live)) = (&self.panel, &self.live) else {
            return;
        };
        if panel.kind != PanelKind::Find {
            return;
        }
        let tasks = live.state().tasks.values().filter_map(|t| {
            Some(Entry {
                id: t.id.clone(),
                title: t.title.clone()?,
                parent: t.parent.clone(),
            })
        });
        out.push(Effect::FindTasks {
            tasks: tasks.collect(),
            question: panel.typed.clone(),
        });
    }

    /// An answer to a question since changed is dropped: the one to the new one follows.
    pub(super) fn tasks_found(
        &mut self,
        question: &str,
        found: Result<Vec<Found>, String>,
        more: bool,
    ) {
        if let Some(panel) = &mut self.panel
            && panel.kind == PanelKind::Find
            && panel.typed == question
        {
            let found = Some(found);
            self.dirty |= panel.found != found || panel.reading != more;
            panel.found = found;
            panel.reading = more;
        }
    }

    pub(super) fn reading_tasks(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| p.reading)
    }

    /// The Project's folder is opened once there is a Project, so what others wrote is there
    /// before the member looks, and what they write reaches others with the panel closed.
    pub(super) fn want_notes(&mut self) {
        let granted = self.ctx.granted.storage_local && self.ctx.granted.topics;
        if let (true, Notes::Closed, Some(live)) = (granted, &self.notes, &self.live) {
            let project = live.state().project_id.clone();
            self.notes = Notes::Opening;
            self.deferred.push_back(Effect::OpenNotes { project });
        }
    }

    pub(super) fn notes_are(&mut self, notes: Notes) {
        if self.notes != notes {
            self.notes = notes;
            self.dirty = true;
        }
    }

    pub(super) fn save_note(&mut self, out: &mut Vec<Effect>) {
        let (Some(panel), Some(live)) = (&mut self.panel, &self.live) else {
            return;
        };
        let text = panel.typed.trim().to_owned();
        if text.is_empty() || !self.notes.is_open() || panel.saving == Saving::Asked {
            return;
        }
        panel.saving = Saving::Asked;
        out.push(Effect::AddNote {
            project: live.state().project_id.clone(),
            text,
        });
    }

    pub(super) fn note_saved(&mut self, result: Result<(), String>) {
        let Some(panel) = self.panel.as_mut().filter(|p| p.saving == Saving::Asked) else {
            return;
        };
        panel.saving = match result {
            Ok(()) => {
                panel.typed.clear();
                Saving::No
            }
            Err(reason) => Saving::Failed(reason),
        };
        self.dirty = true;
    }
}
