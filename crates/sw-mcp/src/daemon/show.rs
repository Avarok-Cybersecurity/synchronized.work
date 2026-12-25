//! `sw-mcp project show`: the daemon keeps one Task per shown checkout and reports on it. All of
//! it is signed but not sealed, so the node and every viewer of the project can read it; what may
//! be in it is decided in [`crate::shown`].

use serde_json::{Value, json};
use sw_model::Visibility;
use sw_protocol::payload::{Payload, TaskFields, TaskOp, TaskWrite, limits};

use super::onboard::{Awaited, words};
use super::onboard_in::Record;
use super::{Daemon, hex};
use crate::shown::{ShowIn, ShownAs, publishes, withholds};

/// What to keep once the node has stored it.
#[derive(Debug)]
pub(crate) struct Change {
    project: String,
    repo: String,
    shown: Option<ShownAs>,
    board: Option<String>,
}

fn title(text: &str) -> Result<String, String> {
    let max = limits::TASK_TITLE_BYTES;
    if text.trim().is_empty() || text.len() > max || text.chars().any(char::is_control) {
        return Err(format!("a name is one line of 1 to {max} bytes"));
    }
    Ok(text.to_owned())
}

fn write(op: TaskOp, task: &str, fields: TaskFields) -> Payload {
    Payload::TaskWrite(TaskWrite {
        op,
        task_id: task.to_owned(),
        fields,
    })
}

fn titled(title: String) -> TaskFields {
    TaskFields {
        title: Some(title),
        ..TaskFields::EMPTY
    }
}

impl Daemon {
    fn change(&mut self, s: ShowIn) -> Result<Change, String> {
        let known = self.projects.projects.get(&s.project);
        let known = known.ok_or("not a project of this device (see sw-mcp project list)")?;
        let before = known.shown.get(&s.repo);
        let (shown, board) = match s.wanted {
            None => {
                before.ok_or("this checkout is not shown there")?;
                // The last one hidden takes the project's name with it.
                let last = known.shown.len() == 1;
                (None, known.board.clone().filter(|_| !last))
            }
            Some(w) => {
                let task = before.map(|b| b.task.clone());
                if w.board.is_some() && known.owner != self.own_id() {
                    return Err("only the project's owner can name it".into());
                }
                let board = w.board.as_deref().map(title).transpose()?;
                let shown = ShownAs {
                    task: task.unwrap_or_else(|| hex(&self.entropy.array::<16>())),
                    label: title(&w.label)?,
                    summaries: w.summaries,
                };
                (Some(shown), board.or_else(|| known.board.clone()))
            }
        };
        Ok(Change {
            project: s.project,
            repo: s.repo,
            shown,
            board,
        })
    }

    pub(super) fn show_preview(&mut self, s: &ShowIn) -> Result<Value, String> {
        let c = self.change(s.clone())?;
        Ok(match &c.shown {
            Some(shown) => self.described(&c.project, shown, c.board.as_deref()),
            None => {
                json!({ "stops": "its Task, state and last line are deleted at the node; what others have already seen cannot be taken back" })
            }
        })
    }

    fn described(&self, project: &str, shown: &ShownAs, board: Option<&str>) -> Value {
        let mut readers = vec!["your own devices".to_owned()];
        let me = self.own_id();
        let known = self.projects.projects.get(project);
        let gone = |id: &str, kid: &str| self.is_gone(id, kid);
        let people = known.map(|k| k.trusted(&me, &gone)).unwrap_or_default();
        let others = people.iter().filter(|p| **p != me);
        readers.extend(others.map(|p| format!("{} ({p})", words(p))));
        readers.push("anyone you admit to the project later".into());
        readers.push("apps linked with a link code for this project".into());
        readers.push("whoever runs the server: this is not end-to-end encrypted".into());
        json!({ "project": project,
            "publishes": publishes(shown, &self.config.device_slug, board),
            "keeps_private": withholds(shown), "readable_by": readers })
    }

    pub(super) fn show_list(&self) -> Value {
        let mut all = Vec::new();
        for (project, known) in &self.projects.projects {
            for (repo, shown) in &known.shown {
                let mut one = self.described(project, shown, known.board.as_deref());
                one["repository_here"] = json!(repo);
                let sent = self.work.show.sent.get(&shown.task);
                one["last_line"] = json!(sent.and_then(|s| s.line.as_deref()));
                all.push(one);
            }
        }
        json!({ "shown": all })
    }

    pub(super) fn show_send(&mut self, s: ShowIn) -> Result<Awaited, String> {
        let c = self.change(s)?;
        let known = self.projects.projects.get(&c.project);
        let before = known.and_then(|k| k.shown.get(&c.repo));
        let board = known.and_then(|k| k.board.clone());
        let mut writes = Vec::new();
        match (&c.shown, before) {
            (Some(s), Some(_)) => {
                writes.push(write(TaskOp::Update, &s.task, titled(s.label.clone())));
            }
            (Some(s), None) => {
                let fields = TaskFields {
                    parent: Some(c.project.clone()),
                    visibility: Some(Visibility::Members),
                    ..titled(s.label.clone())
                };
                writes.push(write(TaskOp::Create, &s.task, fields));
            }
            (None, Some(b)) => writes.push(write(TaskOp::Delete, &b.task, TaskFields::EMPTY)),
            (None, None) => return Err("this checkout is not shown there".into()),
        }
        if c.board != board {
            let name = c.board.clone().unwrap_or_else(|| c.project.clone());
            writes.push(write(TaskOp::Update, &c.project, titled(name)));
        }
        let answer = match &c.shown {
            Some(shown) => self.described(&c.project, shown, c.board.as_deref()),
            None => json!({ "project": c.project, "shown": false }),
        };
        let (mut ids, mut signed) = (Vec::new(), Vec::new());
        for payload in writes {
            let (bytes, id) = self.signed(payload)?;
            ids.push(id);
            signed.push(bytes);
        }
        for bytes in signed {
            self.send(bytes);
        }
        Ok(Awaited::Receipts {
            ids,
            answer,
            record: Some(Record::Shown(c)),
        })
    }

    pub(super) fn record_shown(&mut self, c: Change) -> Result<(), String> {
        let known = self.projects.projects.get_mut(&c.project);
        let known = known.ok_or("the project is no longer known here")?;
        known.board = c.board;
        let before = known.shown.remove(&c.repo);
        if let Some(b) = &before {
            self.work.show.sent.remove(&b.task);
        }
        if let Some(shown) = c.shown {
            if before.is_some_and(|b| b.summaries && !shown.summaries) {
                self.work.show.rewrite.insert(shown.task.clone());
            }
            known.shown.insert(c.repo, shown);
        }
        self.saved()
    }
}
