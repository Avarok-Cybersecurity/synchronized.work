//! Signing one of this Person's Devices out for good. The message is signed by a Device of the
//! Person and verified by every other one against the pinned issuer, so neither the node nor
//! anybody else can sign a Device out. The signed-out Device erases what it holds; the others
//! never seal to it again, so nothing written later opens there.

use data_encoding::BASE64URL_NOPAD;
use serde_json::{Value, json};
use sw_protocol::gate::{BoundDevice, verify_sign_out};
use sw_protocol::payload::pad::pad_limits;
use sw_protocol::payload::{Payload, SignOut};
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;

use super::devices::kid as kid_text;
use super::onboard::Awaited;
use super::pad::hex32;
use super::{Daemon, now_ms};
use crate::adapters::CitadelIdentity;
use crate::ipc::Reply;
use crate::ipc::Request;
use crate::pad::state::{EventKind, SignedOut};

impl Daemon {
    /// The order (26) that signs this Person's Device `kid` out, from this one.
    pub(super) fn sign_out_payload(&self, kid: &str) -> Result<Payload, String> {
        let proof = self.own_proof()?;
        let target = if kid == self.own_kid() {
            proof.clone()
        } else {
            let target = self.proof_of(kid).ok_or("no such device of yours")?;
            let bytes = BASE64URL_NOPAD.decode(target.as_bytes());
            bytes.map_err(|e| e.to_string())?
        };
        Ok(Payload::SignOut(SignOut {
            kid: hex32(kid)?,
            target: Bytes(target),
            proof: Bytes(proof),
        }))
    }

    /// The ENROL of a Device of this Person's, signed out or not.
    fn proof_of(&self, kid: &str) -> Option<&String> {
        let gone = self.pad.signed_out.get(kid).map(|s| &s.proof);
        let known = || self.pad.devices.as_ref()?.get(kid).map(|d| &d.proof);
        gone.or_else(known)
    }

    /// Signs another Device of this Person's out here and now, with or without the node. `None`
    /// if `request` is something else, or this Device's own sign-out.
    pub(super) fn sign_out_now(&mut self, request: &Request) -> Option<Result<Value, String>> {
        let Request::DeviceSignOut { device, keep } = request else {
            return None;
        };
        match self.device_named(device) {
            Ok(kid) if kid != self.own_kid() => Some(self.sign_out_other(&kid, *keep)),
            Ok(_) if *keep => Some(Err(
                "run this on another device of yours: that one keeps the members".into(),
            )),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        }
    }

    /// This Device's own sign-out: it erases itself when the node answers, or does not.
    pub(super) fn sign_out_self(&self) -> Result<(Payload, Value), String> {
        let payload = self.sign_out_payload(&self.own_kid())?;
        let name = &self.config.device_slug;
        Ok((payload, json!({ "signed_out": name, "this_device": true })))
    }

    /// Signs another Device out: it is out here at once, whatever the node does, and the node
    /// is told until it has relayed it. `keep` if it was in good hands until now.
    pub(super) fn sign_out_other(&mut self, kid: &str, keep: bool) -> Result<Value, String> {
        let proof = self.proof_of(kid).ok_or("no such device of yours")?.clone();
        self.pad.sign_outs_due.insert(kid.to_owned());
        let (name, own) = (self.known_name(kid), self.own_kid());
        let from = self.config.device_slug.clone();
        let had = self.forget_device(kid, SignedOut { by: own, proof }, &from, Some(keep));
        self.send_decided();
        self.saved()?;
        let mut next = Vec::new();
        if !had.let_in.is_empty() {
            next.push("let them in again with sw-mcp project members <project> --confirm <id>; if it says who the owner is, sw-mcp project owner <project> <id>");
        }
        if !had.taken_out.is_empty() {
            next.push("whom it had taken out stays out; if that was not you, let them in again with --confirm");
        }
        if !had.signed_out.is_empty() {
            next.push("your other machines and your co-workers' may not have heard that it had signed these out, or a thief did it: if you want them out, sw-mcp device sign-out <key> for each");
        }
        Ok(
            json!({ "signed_out": name, "this_device": false, "told_the_node": self.online,
            "only_it_had_let_in": had.let_in, "it_had_taken_out": had.taken_out,
            "it_had_signed_out": had.signed_out, "next": next }),
        )
    }

    pub(super) fn on_sign_out(&mut self, bytes: &[u8]) {
        if let Err(why) = self.sign_out_in(bytes) {
            log::warn!("refused a sign-out: {why}");
        }
    }

    fn sign_out_in(&mut self, bytes: &[u8]) -> Result<(), String> {
        let signed_in = self.signed_in.as_ref().ok_or("not signed in")?;
        let message = SwMessage::from_bytes(bytes).map_err(|e| format!("{e:?}"))?;
        let (by, target) = verify_sign_out(&message, &signed_in.issuer_pk, &CitadelIdentity)
            .map_err(|e| format!("{e:?}"))?;
        // A Device signed out earlier cannot sign the others out, now or with an old message.
        let kid = kid_text(&target);
        if self.is_signed_out(&by) {
            if by.id_fp.as_str() == self.own_id() {
                self.refused_order(&by.name, &target);
            }
            return Err("signed by a signed-out device".into());
        }
        if by.id_fp.as_str() != self.own_id() {
            self.forget_other(by.id_fp.as_str(), &kid);
            return Ok(());
        }
        if kid == self.own_kid() {
            return self.erase(&by.name);
        }
        if kid != kid_text(&by) {
            self.saw_device(&by);
        }
        self.pad.sign_outs_due.remove(&kid);
        let order = SignedOut {
            by: kid_text(&by),
            proof: BASE64URL_NOPAD.encode(&target.proof),
        };
        self.forget_device(&kid, order, &by.name, None);
        Ok(())
    }

    /// Of two orders the one against the machine that gave the other came first. Only the user
    /// knows whether that machine was retired or stolen, so they are asked.
    fn refused_order(&mut self, by: &str, target: &BoundDevice) {
        if self.is_signed_out(target) {
            return;
        }
        self.saw_device(target);
        if kid_text(target) == self.own_kid() {
            let text =
                format!("{by}, signed out since, had signed this device out; it did not follow");
            let exp = now_ms() + pad_limits::LIFETIME_MS;
            self.pad
                .notice_in(EventKind::DeviceSignedOut, "refused/self", by, &text, exp);
            self.save_pad();
            return self.wake_pad();
        }
        let (kid, name) = (kid_text(target), &target.name);
        let text = format!(
            "{by}, signed out since, had signed out {name}. It still counts as yours here: if you want it out, sw-mcp device sign-out {kid}"
        );
        let exp = now_ms() + pad_limits::LIFETIME_MS;
        let key = format!("refused/{kid}");
        self.pad
            .notice_in(EventKind::DeviceSignedOut, &key, name, &text, exp);
        self.save_pad();
        self.wake_pad();
    }

    pub(super) fn erase_self(&mut self) {
        let name = self.config.device_slug.clone();
        if let Err(e) = self.erase(&name) {
            log::error!("erasing this device: {e}");
        }
    }

    /// This Device was signed out: it forgets everything and starts over as a new, unknown
    /// Device that nobody is signed in on.
    pub(super) fn erase(&mut self, by: &str) -> Result<(), String> {
        log::warn!("this device was signed out from {by}: erasing its keys and notes");
        self.home.erase_device().map_err(|e| e.to_string())?;
        for wait in std::mem::take(&mut self.onboard) {
            let answer = match wait.awaited {
                Awaited::Receipts { answer, .. } if answer["this_device"] == json!(true) => {
                    Reply::Ok(answer)
                }
                _ => Reply::Error("this device was signed out".into()),
            };
            let _ = wait.reply.send(answer);
        }
        let mut fresh = Self::open(self.home.clone(), self.config.clone())?;
        let text = format!("this device was signed out from {by}; run `sw-mcp sign-in` to use it");
        let exp = now_ms() + pad_limits::LIFETIME_MS;
        let name = &fresh.config.device_slug;
        // Sessions wait from the last cursor they saw: counting on, they hear of this too.
        fresh.pad.next_cursor = self.pad.next_cursor;
        fresh
            .pad
            .notice_in(EventKind::DeviceSignedOut, "signout/self", name, &text, exp);
        fresh.pad_waiters = std::mem::take(&mut self.pad_waiters);
        fresh.here = std::mem::take(&mut self.here);
        *self = fresh;
        self.save_pad();
        self.wake_pad();
        Ok(())
    }
}
