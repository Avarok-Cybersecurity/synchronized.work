#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! An entry added to somebody's settings: everything else stays as it was, to the byte.

use serde_json::{Value, json};
use sw_mcp::setup_entry::{has, stdio, with};

const SECTION: &str = "mcpServers";

fn entry() -> Value {
    stdio(&["/opt/sw-mcp".into(), "serve".into()])
}

fn added(text: &str) -> Result<String, String> {
    with(text, SECTION, "sw", &entry())
}

#[test]
fn it_is_added_and_the_rest_is_not_touched() {
    let theirs = "{\n\t\"z\" : [1.50, \"{\\\"mcpServers\\\":{\"],\n\t\"mcpServers\": {\n\t\t\"b\": { \"env\": {\"mcpServers\": \"x\"} },\n\t\t\"a\": {}\n\t},\n\t\"y\": null\n}\n";
    for text in [
        theirs,
        "{}",
        "{\n}\n",
        "{\"mcpServers\":{}}",
        "{\"mcpServers\": {\"a\":{}}}",
        "{\r\n  \"mcpServers\": {\r\n  }\r\n}",
        "{ \"other\": 1 }",
        "",
        " \n",
    ] {
        let after = added(text).unwrap();
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(v[SECTION]["sw"], entry(), "{after}");
        assert_eq!(has(&after, SECTION, "sw"), Ok(true));
        assert_eq!(has(text, SECTION, "sw"), Ok(false), "control");
        let mut rest = after.chars();
        let kept = text.trim().chars().all(|c| rest.any(|r| r == c));
        assert!(kept, "{text:?} is not within {after:?}");
    }
    let after = added(theirs).unwrap();
    let ours =
        "\n    \"sw\": {\"args\":[\"serve\"],\"command\":\"/opt/sw-mcp\",\"type\":\"stdio\"},";
    assert_eq!(after.replacen(ours, "", 1), theirs, "nothing but the entry");
    let new = "{\n  \"mcpServers\": {\n    \"sw\": {\"args\":[\"serve\"],\"command\":\"/opt/sw-mcp\",\"type\":\"stdio\"}\n  }\n}\n";
    assert_eq!(added("").unwrap(), new);
}

#[test]
fn what_cannot_be_kept_is_not_changed() {
    for text in [
        "{ // mine\n \"mcpServers\": {} }",
        "{\"mcpServers\": []}",
        "{\"mcpServers\": null}",
        "[]",
        "{\"mcpServers\": {}",
        "{\"mcp\\u0053ervers\": {\"a\": {}}}",
        "{\"mcpServers\": {}, \"mcpServers\": {\"a\": {}}}",
        "{\"mcpServers\": {\"b\": {}}, \"mcpServers\": {\"a\": {}}}",
    ] {
        assert!(added(text).is_err(), "{text}");
    }
}

#[test]
fn an_entry_is_found_among_comments() {
    let text = r#"{
        // "mcp": {"sw": {}}
        "note": "a // b /* c */ , }", /* "sw": { */
        "mcp": { "sw": { "command": ["x", ], }, },
    }"#;
    assert_eq!(has(text, "mcp", "sw"), Ok(true));
    assert_eq!(has(text, "mcp", "note"), Ok(false));
    assert_eq!(has(text, "note", "sw"), Ok(false));
    assert!(has("{", "mcp", "sw").is_err());
    assert!(has("[]", "mcp", "sw").is_err());
    assert_eq!(json!(has("", "mcp", "sw").unwrap()), json!(false));
}
