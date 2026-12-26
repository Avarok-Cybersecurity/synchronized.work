#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design
#![cfg(target_os = "linux")]

//! What the documented setup line talks to when `tools/one-line-e2e.sh` proves it before a
//! release: the production node, and a sign-in issuer with a published test key that takes one
//! known code. Justified: the real issuer takes no test accounts. Plain HTTP on loopback; the
//! script's web server puts the public names and TLS in front.

mod support;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;

use citadel_identity::{MlDsa65Pk, SignInAssertion, WellKnownCitadel, canonical_domain};
use data_encoding::BASE64URL_NOPAD;
use serde_json::{Value, json};
use support::pad_world::{MemStore, issuer, person, start_node};
use sw_mcp::daemon::now_ms;
use sw_mcp::signin::normalize_code;

const DOMAIN: &str = "work.avarok.net";
const CODE: &str = "K7QM-2XRA";

fn well_known() -> Vec<u8> {
    let key = issuer();
    let doc = WellKnownCitadel {
        v: 1,
        canonical_domain: canonical_domain(DOMAIN).unwrap(),
        citadel_wss: None,
        server_key: key.public_key().clone(),
        former_domains: vec![],
        issued_at_s: 1_794_000_000,
    };
    key.sign_well_known(&doc).unwrap()
}

/// `POST /sign-in/complete`: an assertion for the asking Device, answering its own challenge.
fn complete(body: &[u8]) -> (u16, Vec<u8>) {
    let asked: Value = serde_json::from_slice(body).unwrap();
    if asked["code"] != normalize_code(CODE).unwrap() {
        return (400, json!({"error": "unknown_code"}).to_string().into());
    }
    let verifier = asked["verifier"].as_str().unwrap();
    let verifier = BASE64URL_NOPAD.decode(verifier.as_bytes()).unwrap();
    let (identity, _) = person(0xA5);
    let assertion = SignInAssertion {
        identity: MlDsa65Pk::from_bytes(identity.public_key().as_bytes()).unwrap(),
        device: asked["device"].as_str().unwrap().into(),
        aud: "sw-mcp".into(),
        exp_s: now_ms() / 1000 + 3600,
        nonce: sw_crypto::sha3_256(&verifier),
    };
    let blob = issuer().sign_assertion(&assertion).unwrap();
    let answer = json!({"v": 1, "issuer": DOMAIN, "assertion": BASE64URL_NOPAD.encode(&blob)});
    (200, answer.to_string().into())
}

fn answer(stream: TcpStream) {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).unwrap();
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("content-length:") {
            length = n.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let (status, body) = match request.split(' ').nth(1).unwrap_or_default() {
        "/.well-known/citadel" => (200, well_known()),
        "/sign-in/complete" => complete(&body),
        _ => (404, vec![]),
    };
    let head = format!(
        "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut stream = reader.into_inner();
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(&body).unwrap();
}

#[test]
#[ignore = "serves tools/one-line-e2e.sh until it is stopped"]
fn serve() {
    let ports = std::env::var("ONE_LINE_PORTS").expect("ONE_LINE_PORTS names the file to write");
    let (node, _core) = start_node(MemStore::default());
    let http = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let issuer = http.local_addr().unwrap().port();
    std::fs::write(ports, format!("{node} {issuer}\n")).unwrap();
    for stream in http.incoming() {
        answer(stream.unwrap());
    }
}
