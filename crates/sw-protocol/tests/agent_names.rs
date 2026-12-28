#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! Agents' names and the references that carry them, against `fixtures/agent-names/names.json`,
//! which any other reader of these notes can be held to as well.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use serde_json::Value;
use sw_protocol::agent::{AgentName, NAME_BYTES, Named};
use sw_protocol::payload::PadText;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/agent-names/names.json")).unwrap()
}

fn texts(v: &Value) -> Vec<String> {
    let all = v.as_array().unwrap().iter();
    all.map(|t| t.as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_name_is_short_plain_ascii_or_it_is_none() {
    let f = fixture();
    for name in texts(&f["kept"]) {
        assert_eq!(AgentName::parse(&name).unwrap().as_str(), name);
    }
    for name in texts(&f["refused"]) {
        assert_eq!(AgentName::parse(&name), None, "{name:?}");
    }
}

#[test]
fn whatever_a_client_calls_itself_makes_a_name() {
    for case in fixture()["client"].as_array().unwrap() {
        let case = texts(case);
        let name = AgentName::from_client(&case[0]);
        assert_eq!(name.as_str(), case[1], "{:?}", case[0]);
        assert!(AgentName::parse(name.as_str()).is_some());
    }
}

#[test]
fn agents_of_one_name_are_numbered_within_its_length() {
    let claude = AgentName::parse("claude").unwrap();
    let names = [1, 2, 11].map(|n| claude.numbered(n).to_string());
    assert_eq!(names, ["claude", "claude-2", "claude-11"]);
    let long = AgentName::parse(&"a".repeat(NAME_BYTES)).unwrap();
    let second = long.numbered(2);
    assert!(second.as_str().ends_with("a-2") && AgentName::parse(second.as_str()).is_some());
}

#[test]
fn the_references_say_who_a_note_is_from_and_for() {
    let f = fixture();
    let kid = f["writer_kid"].as_str().unwrap().as_bytes();
    let kid: [u8; 32] = data_encoding::HEXLOWER
        .decode(kid)
        .unwrap()
        .try_into()
        .unwrap();
    for case in f["refs"].as_array().unwrap() {
        let text = PadText {
            body: "b".into(),
            refs: texts(&case["refs"]),
        };
        let (left, named) = text.named(&kid);
        assert_eq!(left.refs, texts(&case["left"]), "{case}");
        let from = named.from.as_ref().map(|a| a.to_string());
        assert_eq!(from.as_deref(), case["from"].as_str(), "{case}");
        let to: Vec<String> = named.to.iter().map(|a| a.to_string()).collect();
        assert_eq!(to, texts(&case["to"]), "{case}");
        let again = left.clone().naming(&named);
        assert_eq!(again.names_agents(), named != Named::default());
        assert_eq!(again.named(&kid), (left, named), "round trip");
    }
}
