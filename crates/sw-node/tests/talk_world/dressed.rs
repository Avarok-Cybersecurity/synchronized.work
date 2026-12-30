//! A world whose page draws looks, and what its tests ask of it.

use citadel_app_sdk_types::calls::conversation::ConversationStatusKind as Kind;
use sw_app_core::talk::{Talk, action};

use super::*;

/// A third machine of the same person, not signed in yet.
pub const M3: u8 = 6;

pub fn dressed() -> TalkWorld {
    let mut w = TalkWorld::new();
    w.dressed = true;
    w.talk = Talk::new(config()).dressed(true);
    w
}

pub fn signed_in(mut w: TalkWorld) -> TalkWorld {
    w.act(action::SIGN_IN, None);
    w.act(action::ENTER, Some(CODE));
    w
}

pub fn dressed_and_signed_in() -> TalkWorld {
    let mut w = dressed();
    w.start();
    w.connect();
    signed_in(w)
}

pub fn kid(w: &TalkWorld, who: u8) -> String {
    hex(&sw_crypto::kid_of(w.pad.dev(who).sign.public_key()))
}

pub fn status(w: &TalkWorld) -> (Kind, String) {
    let status = w.card().guide.as_ref().unwrap().status.clone().unwrap();
    (status.kind, status.text)
}
