//! One input at a time: read the clock, change what is known, say what follows.

use citadel_app_sdk_types::calls::conversation::ConversationEvent;

use super::faces::Without;
use super::linking::{self, Linking, Outcome};
use super::look::Page;
use super::ports::System;
use super::setup::Setup;
use super::{In, Out, Phase, Talk, action, keep};

impl Talk {
    pub fn handle(&mut self, input: In, system: &mut dyn System) -> Vec<Out> {
        if let In::Tick(ms) = input {
            self.now.ms += ms;
            self.burst = false;
            if !self.queue.is_empty() {
                self.work(system);
            }
            self.wait(ms, system);
            if let Some(setup) = &mut self.setup {
                setup.waited_ms = setup.waited_ms.saturating_add(ms);
            }
            self.wait_for_receipts(ms);
        } else if let In::Message(m) = input {
            self.queue.push_back(m);
            if !std::mem::replace(&mut self.burst, true) {
                self.work(system);
            }
        } else if self.read_clock(system) {
            self.other(input, system);
        } else if let In::Did(ConversationEvent::Send { send, .. }) = input {
            let why = "This computer did not say what time it is. It was not sent.";
            self.answer(send, Some(why.into()));
        }
        self.keep_if_due();
        self.finish()
    }

    fn read_clock(&mut self, system: &mut dyn System) -> bool {
        match system.now() {
            Ok(now) => {
                self.now = now;
                true
            }
            Err(why) => {
                self.out.push(Out::Log(format!("the time: {why}")));
                false
            }
        }
    }

    fn work(&mut self, system: &mut dyn System) {
        if self.read_clock(system) {
            while let Some(m) = self.queue.pop_front() {
                self.message(&m);
            }
        }
    }

    fn other(&mut self, input: In, system: &mut dyn System) {
        match input {
            In::Kept { key, value } => self.kept(key, value, system),
            In::Online { cid } => self.online(cid, system),
            In::Offline { why } => {
                self.line.down(why);
                self.connection_dropped();
            }
            In::NotKept { key, reason } if key == keep::DEVICE => self.unkept = Some(reason),
            In::NotKept { key, reason } => {
                self.out
                    .push(Out::Log(format!("{key} is not kept: {reason}")));
            }
            In::NotForgotten { reason } => self.phase = Phase::Undeleted(reason),
            In::Completed(answer) => {
                let phase = std::mem::replace(&mut self.phase, Phase::Reading);
                let Phase::Linking(l) = phase else {
                    self.phase = phase;
                    return;
                };
                if let Some(why) = linking::log_line(&answer) {
                    self.out.push(Out::Log(why));
                }
                let (outcome, back) = l.completed(answer, &self.config, self.now);
                if let Some(l) = back {
                    self.phase = Phase::Linking(l);
                }
                self.linked(outcome, system);
            }
            In::Did(ConversationEvent::Action { id, text }) => self.act(&id, text, system),
            In::Did(ConversationEvent::Send { send, to, text }) => {
                self.write(send, &to, &text, system);
            }
            In::Board(board) => self.board_is(board),
            In::Tasks(tasks) => self.tasks = Some(tasks),
            In::Message(_) | In::Tick(_) => {}
        }
    }

    fn act(&mut self, id: &str, text: Option<String>, system: &mut dyn System) {
        if self.on_board(id, &text) {
            return;
        }
        match (id, &mut self.phase) {
            (action::BOARD, _) => self.ask_for_board(),
            (action::NOTES, _) if self.page == Page::Project => self.go(id),
            (action::NOTES | action::BOTS | action::SETUP, Phase::Signed { .. })
                if self.dressed =>
            {
                self.go(id);
            }
            (action::RETRY, Phase::Unreadable(_)) => self.reread(),
            (action::RETRY, Phase::Signed { .. }) => self.out.push(Out::Reconnect),
            (action::SIGN_IN, Phase::Without(..) | Phase::Linking(_)) => self.link(None, system),
            (action::ENTER, Phase::Linking(l)) => {
                let outcome = l.enter(&text.unwrap_or_default());
                self.linked(outcome, system);
            }
            (action::SIGN_OUT, Phase::Signed { leaving, .. }) => *leaving = true,
            (action::STAY, Phase::Signed { leaving, .. }) => *leaving = false,
            (action::SIGN_OUT_NOW, Phase::Signed { .. } | Phase::Undeleted(_)) => {
                self.forget(Without::SignedOut)
            }
            _ => {}
        }
    }

    fn go(&mut self, id: &str) {
        self.page = match id {
            action::BOTS => Page::Bots,
            action::SETUP => Page::Setup,
            _ => Page::Notes,
        };
        let alone = self.alone() && self.listing() == super::online::Listing::Listed;
        self.setup = match self.page {
            Page::Setup => Some(Setup::begin(&self.devices)),
            Page::Bots if alone => Some(Setup::first()),
            Page::Bots | Page::Notes | Page::Project => None,
        };
    }

    /// A fresh address, with why the one before it is no longer good.
    fn link(&mut self, error: Option<String>, system: &mut dyn System) {
        self.phase = match Linking::begin(&self.config, system) {
            Ok(mut l) => {
                l.error = error;
                Phase::Linking(Box::new(l))
            }
            Err(why) => Phase::Without(Without::NeverSignedIn, Some(why)),
        };
    }

    fn linked(&mut self, outcome: Outcome, system: &mut dyn System) {
        match outcome {
            Outcome::Ask(json) => self.out.push(Out::Complete(json)),
            Outcome::Said => {}
            Outcome::Again(why) => self.link(Some(why), system),
            Outcome::SignedIn(held) => self.signed_in(held, system),
        }
    }
}
