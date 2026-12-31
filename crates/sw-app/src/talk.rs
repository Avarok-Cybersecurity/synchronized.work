//! The conversation's calls: the member's computer (time, randomness, `storage.local`), the
//! issuer through this app's service over `net.host`, and the page (`ui.conversation`). What each answer means is the
//! core's.

use citadel_app_sdk::types::calls::conversation::{ConversationFace, ConversationLook};
use citadel_app_sdk::{Refused, conversation, log, net, storage, system};
use sw_app_core::Input;
use sw_app_core::talk::{In, Now, Out, System};

use crate::app::{SwApp, warn};
use crate::map::{self, reason_of};

#[derive(Debug, Clone, Copy)]
pub struct HostSystem;

impl System for HostSystem {
    fn now(&mut self) -> Result<Now, String> {
        let now = system::now().map_err(|e| reason_of(&e))?;
        Ok(Now { ms: now.unix_ms })
    }

    fn random(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let len = u32::try_from(len).map_err(|e| e.to_string())?;
        system::random_bytes(len).map_err(|e| reason_of(&e))
    }
}

/// The page shows the app's other face when it refuses this one: a defect, for the log.
fn told(what: &'static str) -> impl FnOnce(&mut SwApp, Result<(), Refused>) {
    move |_, r| r.err().iter().for_each(|e| warn(what, e))
}

impl SwApp {
    pub(crate) fn talk(&mut self, out: Out) {
        match out {
            Out::Read(key) => storage::local().get(key).then(move |app: &mut SwApp, r| {
                let value = r.map_err(|e| reason_of(&e));
                app.feed(Input::Talk(In::Kept { key, value }));
            }),
            Out::Write(key, value) => {
                storage::local()
                    .set(key, &value)
                    .then(move |app: &mut SwApp, r| {
                        if let Err(e) = r {
                            let reason = reason_of(&e);
                            app.feed(Input::Talk(In::NotKept { key, reason }));
                        }
                    })
            }
            Out::Forget(key) => storage::local().delete(key).then(|app: &mut SwApp, r| {
                if let Err(e) = r {
                    let reason = reason_of(&e);
                    app.feed(Input::Talk(In::NotForgotten { reason }));
                }
            }),
            Out::Complete(json) => complete(json),
            Out::Show(face, look) => show(*face, look),
            Out::Rows { put, gone } => conversation::rows(put, gone).then(told("rows")),
            Out::Answer { send, refused } => {
                conversation::answer(send, refused).then(told("answer"));
            }
            Out::Board => conversation::hide().then(told("hide")),
            Out::Log(why) => {
                let _ = log::warn(&why);
            }
            // The core does these itself.
            Out::Send(_) | Out::Reconnect | Out::OnBoard { .. } => {}
        }
    }
}

fn show(face: ConversationFace, look: Option<Box<ConversationLook>>) {
    match look {
        Some(look) => conversation::show_with(face, *look).then(told("conversation")),
        None => conversation::show(face).then(told("conversation")),
    }
}

fn complete(json: Vec<u8>) {
    net::host_fetch(map::complete_request_of(json)).then(|app: &mut SwApp, r| {
        let answer = r.map(|r| (r.status, r.body.0)).map_err(|e| reason_of(&e));
        app.feed(Input::Talk(In::Completed(answer)));
    });
}
