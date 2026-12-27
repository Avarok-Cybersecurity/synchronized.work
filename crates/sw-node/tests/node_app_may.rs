#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! What a Device signed in for the app may send. Every other message is refused, and each
//! refusal's control is the same message from one of the same Person's machines.

mod pad_support;
mod support;

use pad_support::*;
use sw_model::EndpointKind;
use sw_model::readiness::Readiness;
use sw_model::space::own_space;
use sw_model::work::Work;
use sw_node::core::{NodeCore, NodeRefusal, PadRefusal};
use sw_protocol::gate::SignedInFor;
use sw_protocol::pad::seal_work;
use sw_protocol::payload::*;
use sw_protocol::signed::SwMessage;
use sw_protocol::wire::Bytes;
use sw_testkit::LabelledEntropy;
use sw_testkit::pad::issuer;

const MACHINE: u8 = 5;

fn world() -> (Pad, String) {
    let mut w = Pad::standard();
    let own = own_space(&w.a.id_fp());
    w.enrol(MACHINE);
    w.enrol(APP);
    (w, own)
}

fn signed_writes(w: &mut Pad, who: u8) -> Vec<Payload> {
    let proof = Bytes(w.dev(who).proof.clone());
    let work = Work {
        agent: "a1".into(),
        repo: "github.com/o/r".into(),
        branch: None,
        files: vec![],
        summary: "s".into(),
    };
    let text = WorkText {
        agents: vec![WorkItem::new(work, NOW)],
    };
    let at = ("p", w.dev(who).cid);
    let body = seal_work(
        &text,
        at,
        &w.recipients(&[2]),
        &mut LabelledEntropy::new("w"),
    )
    .unwrap();
    let invite = Invite {
        project: "p".into(),
        token_hash: [9; 32],
        exp: NOW + HOUR,
    };
    let create = TaskFields {
        title: Some("t".into()),
        visibility: Some(sw_model::Visibility::Members),
        ..TaskFields::EMPTY
    };
    vec![
        Payload::SignOut(SignOut {
            kid: sw_crypto::kid_of(w.dev(6).sign.public_key()),
            target: Bytes(w.dev(6).proof.clone()),
            proof: proof.clone(),
        }),
        Payload::Invite(invite),
        Payload::Members(w.members("p", who, &[], 1, &[2, 3], &[])),
        Payload::PadPolicy(PadPolicy {
            project: "p".into(),
            retention_ms: HOUR,
        }),
        Payload::TaskWrite(TaskWrite {
            op: TaskOp::Create,
            task_id: format!("t{who}"),
            fields: create,
        }),
        Payload::JoinAnswer(JoinAnswer {
            request_id: [1; 32],
            accept: true,
            reason: None,
        }),
        Payload::JoinRequest(JoinRequest {
            task_id: "p".into(),
            note: "n".into(),
            readiness: Readiness::from_permille(1000).unwrap(),
            agent_id: None,
            invite: None,
        }),
        Payload::Link(Link {
            op: LinkOp::Code,
            code: "ABCD2345".into(),
            acting_username: None,
            install_id: None,
            node_id: None,
        }),
        Payload::StatusUpdate(StatusUpdate {
            agent_id: format!("agent{who}"),
            task_id: "p".into(),
            lane: sw_model::Lane::Running,
            blockers: vec![],
            harness: "h".into(),
        }),
        Payload::ProgressEvent(ProgressEvent {
            agent_id: format!("agent{who}"),
            events: vec![],
        }),
        Payload::Suggestion(Suggestion {
            task_id: "p".into(),
            text: "s".into(),
        }),
        Payload::WorkBoard(WorkBoard {
            project: "p".into(),
            body,
            proof,
        }),
    ]
}

fn is_not_for_an_app(answer: &Result<Vec<(u64, Vec<u8>)>, NodeRefusal>) -> bool {
    match answer {
        Err(NodeRefusal::NotForAnApp) => true,
        Err(_) => false,
        Ok(sent) => receipts(sent)
            .iter()
            .any(|(_, stored, why)| !stored && why.as_deref() == Some("NotForAnApp")),
    }
}

#[test]
fn an_app_writes_notes_and_nothing_else() {
    let (mut w, own) = world();
    w.enrol(6);
    for payload in signed_writes(&mut w, APP) {
        let typ = payload.typ();
        let stored = w.stored.clone();
        let answer = w.send(APP, payload, 60_000);
        assert!(is_not_for_an_app(&answer), "type {typ}: {answer:?}");
        assert_eq!(w.stored, stored, "type {typ} stored something");
    }
    // Last machine first signs another one out, so it goes last.
    for payload in signed_writes(&mut w, MACHINE).into_iter().rev() {
        let typ = payload.typ();
        let answer = w.send(MACHINE, payload, 60_000);
        assert!(
            !is_not_for_an_app(&answer),
            "control, type {typ}: {answer:?}"
        );
    }
    let note = w.note_in(&own, APP, &[1, MACHINE], PadScope::All);
    assert_eq!(
        reached(&w.raw(APP_CID, &note).unwrap(), &note),
        vec![101, 105]
    );
    let note = w.note(APP, &[2, 3], PadScope::All);
    assert_eq!(
        reached(&w.raw(APP_CID, &note).unwrap(), &note),
        vec![102, 103]
    );
}

#[test]
fn an_app_reads_and_the_unsigned_rest_is_refused() {
    let (mut w, own) = world();
    let ask = |p| SwMessage::Unsigned(p).to_bytes().unwrap();
    let directory = ask(Payload::PadDirectory(PadDirectory {
        project: own,
        members: None,
        retention_ms: None,
    }));
    assert!(!directories(&w.raw(APP_CID, &directory).unwrap()).is_empty());
    let subscribe = ask(Payload::Subscribe(Subscribe {
        op: SubscribeOp::Subscribe,
        project_id: "p".into(),
        since_cursor: 0,
    }));
    assert!(!w.raw(APP_CID, &subscribe).unwrap().is_empty());
    let pending = ask(Payload::JoinPending(JoinPending {
        project: None,
        requests: None,
    }));
    let redeem = ask(Payload::Link(Link {
        op: LinkOp::Redeem,
        code: "ABCD2345".into(),
        acting_username: Some("alice".into()),
        install_id: Some("inst-0123456789".into()),
        node_id: Some("node-7".into()),
    }));
    for bytes in [pending, redeem] {
        assert_eq!(w.raw(APP_CID, &bytes), Err(NodeRefusal::NotForAnApp));
        assert!(w.raw(105, &bytes).is_ok(), "control");
    }
}

#[test]
fn an_assertion_for_the_app_enrols_a_device_only() {
    let (mut w, _) = world();
    let kinds = [EndpointKind::Controller, EndpointKind::Device];
    let [controller, device] = kinds.map(|k| {
        w.app
            .enrol_as(SignedInFor::App, k, NOW + 1000, 200 + k as u8)
    });
    assert_eq!(w.raw(APP_CID, &controller), Err(NodeRefusal::NotForAnApp));
    assert!(
        w.raw(APP_CID, &device).is_ok(),
        "control: it renews its own"
    );
    let machine =
        w.e.enrol_as(SignedInFor::Machine, kinds[0], NOW + 1000, 210);
    assert!(w.raw(105, &machine).is_ok(), "control");
}

#[test]
fn the_node_still_knows_the_app_after_a_restart() {
    let (mut w, _) = world();
    let mut node = NodeCore::new(support::rules(&issuer()));
    for (k, v) in &w.stored {
        node.load(k, v).unwrap();
    }
    w.node = node;
    w.online(APP_CID);
    w.online(105);
    w.enrol(6);
    let out = w.sign_out(APP, 6);
    assert_eq!(w.raw(APP_CID, &out), Err(NodeRefusal::NotForAnApp));
    let out = w.sign_out(MACHINE, APP);
    assert!(w.raw(105, &out).is_ok(), "a machine signs the app out");
    assert!(w.node.directory().endpoint(APP_CID).is_none());
}

#[test]
fn an_app_acknowledges_nothing() {
    let (mut w, own) = world();
    let note = w.note_in(&own, 1, &[MACHINE, APP], PadScope::All);
    assert_eq!(reached(&w.raw(101, &note).unwrap(), &note), vec![105, 107]);
    let ack = w.ack_in(&own, APP, id_of(&note));
    let refused = vec![(APP_CID, false, Some("NotForAnApp".to_owned()))];
    assert_eq!(receipts(&w.raw(APP_CID, &ack).unwrap()), refused);
    let theirs = w.note_for(2, &[1, APP], &[1]);
    w.raw(102, &theirs).unwrap();
    let ack = w.ack(APP, id_of(&theirs));
    assert_eq!(receipts(&w.raw(APP_CID, &ack).unwrap()), refused);
    let ack = w.ack(1, id_of(&theirs));
    let sent = w.raw(101, &ack).unwrap();
    assert_eq!(
        reached(&sent, &ack),
        vec![APP_CID, 102],
        "control: a machine settles it"
    );
    assert_eq!(PadRefusal::NotForAnApp.reason(), "NotForAnApp");
}
