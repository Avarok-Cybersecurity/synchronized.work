//! What the machines write: notes and answers sealed to each other and to the app.

use super::*;

impl TalkWorld {
    /// The keys the app enrolled, as another Device seals to them.
    pub fn app(&self) -> sw_protocol::gate::BoundDevice {
        let issuer = self.issuer.public_key().as_bytes().to_vec();
        let find = |b: &Vec<u8>| {
            sw_protocol::gate::verify_proof(b, &issuer, &sw_node::identity::CitadelIdentity).ok()
        };
        self.sent
            .iter()
            .rev()
            .find_map(find)
            .expect("the app enrolled")
    }

    fn text(&self, who: u8, body: &str, by: Option<&str>, to: Option<(u8, &str)>) -> PadText {
        let at = |who: u8, agent: &str| {
            let kid = sw_crypto::kid_of(self.pad.dev(who).sign.public_key());
            AgentAt::new("dev", &kid, AgentName::parse(agent).unwrap())
        };
        let named = Named {
            from: by.map(|a| at(who, a)),
            to: to.map(|(d, a)| at(d, a)).into_iter().collect(),
        };
        PadText {
            body: body.into(),
            refs: vec![],
        }
        .naming(&named)
    }

    /// A note from `who`'s agent to the machines `to`, and a copy for the app.
    pub fn note(
        &mut self,
        who: u8,
        to: &[u8],
        (by, body): (Option<&str>, &str),
        agent: Option<(u8, &str)>,
    ) -> Vec<u8> {
        let kid = sw_crypto::kid_of(self.pad.dev(who).sign.public_key());
        let place = Place {
            project: &self.own,
            writer: &kid,
            about: None,
        };
        let text = self.text(who, body, by, agent).bound(place).unwrap();
        let app = self.app();
        let mut recipients = self.pad.recipients(to);
        recipients.push(sw_protocol::pad::Recipient {
            cid: app.cid,
            seal_pk: &app.seal_pk,
        });
        let sealed = seal_text(&text, &recipients, &mut LabelledEntropy::new(body)).unwrap();
        let payload = Payload::PadNote(PadNote {
            project: self.own.clone(),
            scope: PadScope::All,
            to: vec![],
            body: sealed,
            proof: Bytes(self.pad.dev(who).proof.clone()),
        });
        self.pad.signed(who, payload, HOUR)
    }

    /// Sends what `who` signed, and hands the app what the node relays to it.
    pub fn send(&mut self, who: u8, bytes: &[u8]) {
        let cid = self.pad.dev(who).cid;
        let sent = self.pad.raw(cid, bytes).unwrap();
        self.deliver(sent);
    }

    pub fn answer(&mut self, who: u8, note: &[u8], (by, body): (Option<&str>, &str), copy: bool) {
        let id = id_of(note);
        let kid = sw_crypto::kid_of(self.pad.dev(who).sign.public_key());
        let place = Place {
            project: &self.own,
            writer: &kid,
            about: Some(&id),
        };
        let text = self.text(who, body, by, None).bound(place).unwrap();
        let app = self.app();
        // The reply is for the note's writer: the app itself, or the other machine.
        let writer: &[u8] = match (body_of(note).from, who) {
            (APP_CID, _) => &[],
            (_, M1) => &[M2],
            _ => &[M1],
        };
        let mut recipients = self.pad.recipients(writer);
        if copy {
            recipients.push(sw_protocol::pad::Recipient {
                cid: app.cid,
                seal_pk: &app.seal_pk,
            });
        }
        let reply = seal_text(&text, &recipients, &mut LabelledEntropy::new(body)).unwrap();
        let payload = Payload::PadAck(PadAck {
            project: self.own.clone(),
            note_id: id,
            reply: Some(reply),
            proof: Bytes(self.pad.dev(who).proof.clone()),
        });
        let bytes = self.pad.signed(who, payload, HOUR);
        self.send(who, &bytes);
    }

    pub fn row(&self, note: &[u8]) -> &ConversationRow {
        &self.rows[&hex(&id_of(note))]
    }

    /// The person sends `text` to the machines `to`.
    pub fn write(&mut self, send: u32, to: &[u8], text: &str) {
        let kid = |who: &u8| hex(&sw_crypto::kid_of(self.pad.dev(*who).sign.public_key()));
        let to = to.iter().map(kid).collect();
        self.feed(In::Did(ConversationEvent::Send {
            send,
            to,
            text: text.into(),
        }));
    }

    /// `who` signs the machine `other` out, and the node says so to everyone.
    pub fn sign_machine_out(&mut self, who: u8, other: u8) {
        let payload = Payload::SignOut(SignOut {
            kid: sw_crypto::kid_of(self.pad.dev(other).sign.public_key()),
            target: Bytes(self.pad.dev(other).proof.clone()),
            proof: Bytes(self.pad.dev(who).proof.clone()),
        });
        let bytes = self.pad.signed(who, payload, 60_000);
        self.send(who, &bytes);
    }

    /// The 26 with which `who` signs the app out.
    pub fn sign_app_out(&mut self, who: u8) -> Vec<u8> {
        let proof = |b: &&Vec<u8>| SignedInFor::of_accepted_enrol(b).is_some();
        let target = self.sent.iter().find(proof).cloned().unwrap();
        let payload = Payload::SignOut(SignOut {
            kid: sw_crypto::kid_of(&self.app().sign_pk),
            target: Bytes(target),
            proof: Bytes(self.pad.dev(who).proof.clone()),
        });
        self.pad.signed(who, payload, 60_000)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(bytes)
}

pub fn body_of(bytes: &[u8]) -> sw_protocol::body::Body {
    let SwMessage::Signed { signed, .. } = SwMessage::from_bytes(bytes).unwrap() else {
        panic!("a signed message")
    };
    sw_protocol::body::Body::from_bytes(&signed.body.0).unwrap()
}
