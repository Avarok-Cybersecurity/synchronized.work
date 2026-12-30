//! One request of the Citadel App, as it goes on a workspace served from the sign-in server's own
//! address: the member's agent decides it by its real policy (`citadel-app-net-policy`),
//! synchronized.work relays it by its real rule (`sw_worker::relay`), and the sign-in server is the
//! KAT issuer, by the contract's rule for a completion (`sign-in-with-citadel.md` §1b).

use std::net::{IpAddr, Ipv4Addr};

use citadel_app_net_policy::{Deployment, Egress, EgressRequest, NetGrant, Verdict, decide};
use citadel_identity::{Identity, MlDsa65Pk, SignInAssertion};
use data_encoding::BASE64URL_NOPAD as B64;
use serde_json::{Value, json};
use sw_mcp::daemon::now_ms;
use sw_worker::relay;

const CODE: &str = "K7QM-2XRA";
const ISSUER: &str = "work.avarok.net";
/// What every name resolves to: a public address, which nothing here connects to.
const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::new(104, 16, 0, 1));

fn said(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

/// The answer's status and body, or `None`: the agent lets the request go nowhere.
pub type Fetched = Option<(u16, Vec<u8>)>;

/// `hosts`: the install's `net.host` hosts, comma separated.
pub fn fetch(identity: &Identity, hosts: &str, asked: &Value) -> Result<Fetched, String> {
    let text = |k: &str| asked[k].as_str().ok_or(format!("a fetch has a {k}"));
    let body = B64.decode(text("body")?.as_bytes()).map_err(said)?;
    let hosts: Vec<&str> = hosts.split(',').collect();
    let grant = NetGrant::new(Egress::Host { private: false }, &hosts).map_err(said)?;
    let request = EgressRequest {
        method: text("method")?,
        url: text("url")?,
        headers: &[("content-type".into(), "application/json".into())],
        body_len: u64::try_from(body.len()).map_err(said)?,
    };
    let page = Deployment {
        page_origin_host: ISSUER.into(),
    };
    let target = match decide(&request, &[PUBLIC], &grant, &page) {
        Verdict::Allow(allowed) => allowed.target,
        Verdict::Policy(why) => {
            eprintln!("the agent refused {}: {why:?}", request.url);
            return Ok(None);
        }
    };
    let here = request.url == format!("https://{}{}", target.host, relay::PATH);
    if !here || target.host != relay::CLIENT {
        return Ok(Some((404, Vec::new())));
    }
    Ok(Some(relayed(identity, &body)?))
}

fn relayed(identity: &Identity, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let ask = match relay::forwardable(body) {
        Ok(ask) => ask,
        Err(no) => return Ok((no.status(), no.body())),
    };
    let (status, answer) = complete(identity, &ask)?;
    Ok(match relay::answered(status, &answer) {
        Ok(status) => (status, answer),
        Err(no) => (no.status(), no.body()),
    })
}

/// The issuer, for a person who approved whatever address the App showed.
fn complete(identity: &Identity, ask: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let r: Value = serde_json::from_slice(ask).map_err(said)?;
    if r["code"] != CODE {
        let refused = json!({ "error": "unknown_code" });
        return Ok((400, refused.to_string().into_bytes()));
    }
    let text = |k: &str| r[k].as_str().ok_or(format!("a completion has a {k}"));
    let (device, verifier) = (text("device")?, text("verifier")?);
    let verifier = B64.decode(verifier.as_bytes()).map_err(said)?;
    let len = u16::try_from(device.len()).map_err(said)?.to_be_bytes();
    let tag = b"citadel-sign-in-challenge-v2\0";
    let challenge = [tag, verifier.as_slice(), &len, device.as_bytes()].concat();
    let assertion = SignInAssertion {
        identity: MlDsa65Pk::from_bytes(identity.public_key().as_bytes()).map_err(said)?,
        device: device.to_owned(),
        aud: relay::CLIENT.into(),
        exp_s: now_ms() / 1000 + 86_400,
        nonce: sw_crypto::sha3_256(&challenge),
    };
    let signed = super::kat_issuer()?
        .sign_assertion(&assertion)
        .map_err(said)?;
    let answer = json!({ "v": 1, "issuer": ISSUER, "assertion": B64.encode(&signed) });
    Ok((200, answer.to_string().into_bytes()))
}
