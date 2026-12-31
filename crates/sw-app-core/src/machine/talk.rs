//! The conversation in the canvas's place ([`crate::talk`]): it is told when the session is
//! greeted and what the node relays for it, and it is shown or left.

use citadel_app_sdk_types::calls::conversation::ConversationCard;
use sw_client::{SessionPort, SessionState};

use super::{App, Effect};
use crate::board_card;
use crate::link::LinkRecord;
use crate::measure::HostText;
use crate::screen::{AppError, EmptyReason, Screen};
use crate::talk::{In, Out, System, Talk, tasks};

#[derive(Debug)]
pub(super) struct Conversation {
    talk: Talk,
    system: Box<dyn System>,
    /// It is on the page; the canvas is not drawn.
    on: bool,
    /// What the app opens with is decided once.
    decided: bool,
    up: bool,
    /// The project's tasks changed since it was told.
    tasks_due: bool,
    /// What it was told of the board, and of why there is no connection.
    board: Option<ConversationCard>,
    why: Option<String>,
}

impl<M: HostText> App<M> {
    /// With the conversation, on a host that draws one.
    #[must_use]
    pub fn with_talk(mut self, talk: Talk, system: Box<dyn System>) -> Self {
        self.talk = Some(Conversation {
            talk,
            system,
            on: false,
            decided: false,
            up: false,
            tasks_due: false,
            board: None,
            why: None,
        });
        self
    }

    pub fn talks(&self) -> bool {
        self.talk.as_ref().is_some_and(|c| c.on)
    }

    /// The canvas is what is shown. Where the page draws looks it is the tree's alone.
    pub(super) fn has_canvas(&self) -> bool {
        let looks = self.talk.as_ref().is_some_and(|c| c.talk.is_dressed());
        !self.talks() && (!looks || self.screen == Screen::Live)
    }

    /// The link screen, while the node would take no code: a signed-in app may only read and write.
    pub(super) fn is_link_shut(&self) -> bool {
        let signed_in = self.talk.as_ref().and_then(|c| c.talk.is_signed_in());
        matches!(self.screen, Screen::NeedsLink(_)) && signed_in == Some(true)
    }

    pub(super) fn has_talk(&self) -> bool {
        self.talk.is_some()
    }

    pub(super) fn talk_wants_frames(&self) -> bool {
        self.talk.as_ref().is_some_and(|c| c.talk.wants_frames())
    }

    pub(super) fn talk_start(&mut self, out: &mut Vec<Effect>) {
        if let Some(c) = &mut self.talk {
            let outs = c.talk.start();
            self.talk_does(outs, out);
        }
    }

    pub(super) fn talk_input(&mut self, input: In, out: &mut Vec<Effect>) {
        if let Some(c) = &mut self.talk {
            let outs = c.talk.handle(input, c.system.as_mut());
            self.talk_does(outs, out);
        }
    }

    /// The app is closing: what is not kept yet.
    pub fn close(&mut self) -> Vec<Effect> {
        let outs = self.talk.as_mut().map(|c| c.talk.close());
        outs.into_iter().flatten().map(Effect::Talk).collect()
    }

    fn talk_does(&mut self, outs: Vec<Out>, out: &mut Vec<Effect>) {
        for o in outs {
            match o {
                Out::Send(bytes) => {
                    if let Err(e) = self.session.send(bytes) {
                        let reason = format!("a message of the conversation: {e:?}");
                        out.push(Effect::Fault { reason });
                    }
                }
                Out::Show(..) | Out::Rows { .. } if !self.talks() => {}
                Out::Board => self.leave_talk(out),
                Out::Reconnect => {
                    self.again.ask();
                    self.retry(out);
                }
                Out::OnBoard { action, text } => self.on_board(action, text, out),
                o => out.push(Effect::Talk(o)),
            }
        }
    }

    pub(super) fn enter_talk(&mut self, out: &mut Vec<Effect>) {
        if let Some(c) = &mut self.talk {
            c.on = true;
            let outs = c.talk.show_talk();
            self.talk_does(outs, out);
        }
    }

    /// Where the page draws looks: what the board shows unless it is the tree.
    fn tell_board(&mut self, out: &mut Vec<Effect>) {
        let shut = Screen::Empty(EmptyReason::SignedIn);
        let screen = match self.is_link_shut() {
            true => &shut,
            false => &self.screen,
        };
        let board = board_card::of(screen, self.again.failed.as_ref(), self.again.asked);
        let Some(c) = self.talk.as_mut().filter(|c| c.talk.is_dressed()) else {
            return;
        };
        if c.board != board {
            c.board.clone_from(&board);
            self.talk_input(In::Board(board.map(Box::new)), out);
        }
    }

    /// The board is what the member came for and it is no tree: the page shows its card.
    fn opens_board(&mut self, out: &mut Vec<Effect>) {
        let Some(c) = &mut self.talk else { return };
        if !c.on && c.board.is_some() && c.talk.is_signed_in().is_some() {
            c.on = true;
            let outs = c.talk.show_board();
            self.talk_does(outs, out);
        }
    }

    fn leave_talk(&mut self, out: &mut Vec<Effect>) {
        if let Some(c) = &mut self.talk {
            c.on = false;
            self.dirty = true;
            out.push(Effect::Talk(Out::Board));
        }
    }

    pub(super) fn tasks_changed(&mut self) {
        if let Some(c) = &mut self.talk {
            c.tasks_due = true;
        }
    }

    /// After every input: tells the conversation about the session, and opens with it.
    pub(super) fn talk_follows(&mut self, out: &mut Vec<Effect>) {
        let due = self.talk.as_mut().map(|c| &mut c.tasks_due);
        if due.is_some_and(std::mem::take)
            && let Some(live) = &self.live
        {
            let tasks = tasks(live.state());
            self.talk_input(In::Tasks(tasks), out);
        }
        let Some(was_up) = self.talk.as_ref().map(|c| c.up) else {
            return;
        };
        self.tell_board(out);
        let state = self.session.state();
        if matches!(self.screen, Screen::Error(AppError::Storage { .. }))
            && matches!(state, SessionState::Connected { .. })
            && !self.greeted
        {
            // The board waits for its link; the conversation needs none.
            self.greeted = true;
            self.say_hello();
        }
        let up = match state {
            SessionState::Connected { cid } if self.greeted => Some(cid),
            _ => None,
        };
        let why = match &self.screen {
            Screen::Error(e) if up.is_none() => Some(e.what_happened()),
            _ => None,
        };
        if let Some(c) = &mut self.talk {
            c.up = up.is_some();
        }
        let news = match &mut self.talk {
            Some(c) if up.is_some() => c.why.take().is_some(),
            Some(c) if why.is_some() && c.why != why => {
                c.why.clone_from(&why);
                true
            }
            _ => false,
        };
        match up {
            Some(cid) if !was_up => self.talk_input(In::Online { cid }, out),
            None if was_up || news => self.talk_input(In::Offline { why }, out),
            _ => {}
        }
        self.talk_opens(out);
        self.opens_board(out);
    }

    /// The app opens on the conversation, unless it is not signed in and a project's board is
    /// what the member linked it for.
    fn talk_opens(&mut self, out: &mut Vec<Effect>) {
        let Some(c) = self.talk.as_mut().filter(|c| !c.decided) else {
            return;
        };
        let failed = matches!(self.screen, Screen::Error(_));
        let on = match (c.talk.is_signed_in(), &self.link) {
            (None, _) => return,
            (Some(true), _) => true,
            (Some(false), Some(Some(LinkRecord { project: Some(_) }))) => false,
            (Some(false), Some(_)) => true,
            (Some(false), None) if failed => true,
            (Some(false), None) => return,
        };
        c.decided = true;
        if on {
            self.enter_talk(out);
        }
    }
}
