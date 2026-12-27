//! The shared folder with the notes: opened on the App's topic, read again whenever a member
//! changes it. What is in it and what may be is [`crate::notes`]'s.

use citadel_app_sdk::fs::{self, Limits, Shared};
use citadel_app_sdk::{AppContext, task};
use sw_app_core::Input;

use crate::app::SwApp;
use crate::{config, notes};

const LIMITS: Limits =
    Limits::for_topic(config::NOTES_TOPIC_LIMITS.0, config::NOTES_TOPIC_LIMITS.1);

pub(crate) struct NotesFolder {
    ctx: AppContext,
    open: Option<Shared>,
    project: String,
    /// One reading at a time; a change meanwhile asks for one more after it.
    reading: bool,
    again: bool,
}

impl std::fmt::Debug for NotesFolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let open = self.open.is_some();
        f.debug_struct("NotesFolder").field("open", &open).finish()
    }
}

impl NotesFolder {
    pub fn new(ctx: AppContext) -> Self {
        Self {
            ctx,
            open: None,
            project: String::new(),
            reading: false,
            again: false,
        }
    }
}

fn failed(e: &std::io::Error) -> Input {
    Input::NotesFailed {
        reason: e.to_string(),
    }
}

impl SwApp {
    pub(crate) fn open_notes(&mut self, project: String) {
        self.folder.project = project;
        if self.folder.open.is_some() {
            return self.read_notes();
        }
        let ctx = self.folder.ctx.clone();
        let topic = config::NOTES_TOPIC;
        task::spawn_then(
            async move { fs::shared(&ctx, topic, LIMITS, |app: &mut SwApp, _| app.read_notes()).await },
            |app: &mut SwApp, opened| match opened {
                Ok(folder) => {
                    app.folder.open = Some(folder);
                    app.read_notes();
                }
                Err(e) => app.feed(failed(&e)),
            },
        );
    }

    fn read_notes(&mut self) {
        if std::mem::replace(&mut self.folder.reading, true) {
            self.folder.again = true;
            return;
        }
        let Some(folder) = self.folder.open.clone() else {
            self.folder.reading = false;
            return;
        };
        let project = self.folder.project.clone();
        task::spawn_then(
            async move {
                let read = notes::list(&*folder, &project).await;
                (project, read)
            },
            |app: &mut SwApp, (project, read)| {
                app.folder.reading = false;
                let again = std::mem::take(&mut app.folder.again);
                let current = project == app.folder.project;
                if current {
                    app.feed(match read {
                        Ok(notes) => Input::Notes { notes },
                        Err(e) => failed(&e),
                    });
                }
                if again || !current {
                    app.read_notes();
                }
            },
        );
    }

    pub(crate) fn add_note(&mut self, project: String, text: String) {
        let Some(folder) = self.folder.open.clone() else {
            return;
        };
        let me = self.folder.ctx.acting_username.clone();
        task::spawn_then(
            async move { notes::add(&*folder, &project, &me, &text).await },
            |app: &mut SwApp, kept: std::io::Result<()>| {
                app.feed(Input::NoteSaved {
                    result: kept.map_err(|e| e.to_string()),
                });
                app.read_notes();
            },
        );
    }
}
