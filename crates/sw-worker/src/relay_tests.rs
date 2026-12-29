use serde_json::{Value, json};

use super::*;

type Tested = Result<(), Box<dyn std::error::Error>>;

fn completion() -> Value {
    json!({
        "v": 2, "client": "synchronized.work", "code": "ZTBN-PG9A",
        "verifier": "M5KIIDSMpWihPSDi-F8rzj4tGCdAedQ1MiJSu-ytIy8",
        "device": "citadel-app#lo3-DPqjiOqiG7LBLzafCLu0_FaUUCCVp21nsDEOibY",
    })
}

fn with(name: &str, value: Value) -> Vec<u8> {
    let mut body = completion();
    body[name] = value;
    body.to_string().into_bytes()
}

#[test]
fn a_version_2_completion_is_forwarded_as_it_is() -> Tested {
    let sent = forwardable(completion().to_string().as_bytes()).map_err(|r| format!("{r:?}"))?;
    assert_eq!(serde_json::from_slice::<Value>(&sent)?, completion());
    Ok(())
}

#[test]
fn nothing_else_is() {
    let short =
        json!({ "v": 2, "client": "synchronized.work", "code": "ZTBN-PG9A", "verifier": "M5" });
    let twice = completion()
        .to_string()
        .replacen('{', "{\"device\":\"other#x\",", 1);
    for (why, body) in [
        ("version 1", with("v", json!(1))),
        ("version 3", with("v", json!(3))),
        ("no number", with("v", json!("2"))),
        ("the command line's client", with("client", json!("sw-mcp"))),
        ("another member", with("password", json!("x"))),
        ("a member less", short.to_string().into_bytes()),
        ("a member twice", twice.into_bytes()),
        ("a list", b"[]".to_vec()),
        ("no JSON", b"v=2".to_vec()),
        ("nothing", Vec::new()),
    ] {
        assert_eq!(forwardable(&body), Err(Refusal::NotForwarded), "{why}");
    }
    let long = with("code", json!("Z".repeat(REQUEST_MAX)));
    assert_eq!(forwardable(&long), Err(Refusal::TooLarge));
}

#[test]
fn the_issuers_assertion_and_its_refusals_come_back() {
    assert_eq!(answered(200, br#"{"v":1}"#), Ok(200));
    assert_eq!(answered(400, br#"{"error":"unknown_code"}"#), Ok(400));
}

#[test]
fn a_redirect_an_error_page_and_a_flood_are_no_answer() {
    let flood = json!({ "assertion": "A".repeat(ANSWER_MAX) }).to_string();
    for (status, body) in [
        (302, "{}"),
        (503, "{}"),
        (200, "<!doctype html>"),
        (200, "[]"),
        (200, flood.as_str()),
    ] {
        assert_eq!(
            answered(status, body.as_bytes()),
            Err(Refusal::NoAnswer),
            "{status}"
        );
    }
}

#[test]
fn a_refusal_says_what_it_is() -> Tested {
    for refusal in [
        Refusal::NotJson,
        Refusal::TooLarge,
        Refusal::NotForwarded,
        Refusal::TooMany,
        Refusal::NoAnswer,
    ] {
        let body: Value = serde_json::from_slice(&refusal.body())?;
        assert!(body["error"].is_string() && body["detail"].is_string());
        assert!(refusal.status() >= 400);
    }
    Ok(())
}

#[test]
fn json_is_told_by_its_type() {
    assert!(is_json(Some("application/json")));
    assert!(is_json(Some("Application/JSON; charset=utf-8")));
    assert!(!is_json(Some("application/jsonp")));
    assert!(!is_json(Some("text/plain")));
    assert!(!is_json(None));
}
