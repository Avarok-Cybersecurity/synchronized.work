//! Asking the issuer for a completion (`relay` says what is asked and what comes back).

use futures::StreamExt;
use futures::future::{Either, select};
use worker::{
    AbortController, ByteStream, Delay, Env, Fetch, Headers, Method, Request, RequestInit,
    RequestRedirect, Response, Result,
};

use crate::relay::{self, Refusal};

/// The address Cloudflare saw the request come from.
const CLIENT_ADDRESS: &str = "cf-connecting-ip";

pub async fn complete(req: Request, env: &Env) -> Result<Response> {
    let (status, body) = match relayed(req, env).await? {
        Ok(answer) => answer,
        Err(refusal) => (refusal.status(), refusal.body()),
    };
    let mut response = Response::from_bytes(body)?.with_status(status);
    let headers = response.headers_mut();
    headers.set("content-type", "application/json")?;
    headers.set("cache-control", "no-store")?;
    Ok(response)
}

type Relayed = core::result::Result<(u16, Vec<u8>), Refusal>;

async fn relayed(mut req: Request, env: &Env) -> Result<Relayed> {
    // Without an address there is one bucket for all of them.
    let from = req.headers().get(CLIENT_ADDRESS)?.unwrap_or_default();
    if !env.rate_limiter(relay::LIMITER)?.limit(from).await?.success {
        return Ok(Err(Refusal::TooMany));
    }
    if !relay::is_json(req.headers().get("content-type")?.as_deref()) {
        return Ok(Err(Refusal::NotJson));
    }
    let Some(body) = at_most(relay::REQUEST_MAX, req.stream()).await else {
        return Ok(Err(Refusal::TooLarge));
    };
    let ask = match relay::forwardable(&body) {
        Ok(ask) => ask,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let aborted = AbortController::default();
    let answer = {
        let signal = aborted.signal();
        let asking = std::pin::pin!(ask_issuer(ask, &signal));
        let late = Delay::from(core::time::Duration::from_millis(relay::WAIT_MS));
        match select(asking, late).await {
            Either::Left((answer, _)) => answer,
            Either::Right(_) => None,
        }
    };
    let Some((status, body)) = answer else {
        aborted.abort();
        return Ok(Err(Refusal::NoAnswer));
    };
    Ok(relay::answered(status, &body).map(|status| (status, body)))
}

/// `None`: it could not be asked, or did not answer.
async fn ask_issuer(ask: Vec<u8>, signal: &worker::AbortSignal) -> Option<(u16, Vec<u8>)> {
    let headers = Headers::new();
    headers.set("content-type", "application/json").ok()?;
    let init = RequestInit {
        method: Method::Post,
        headers,
        body: Some(js_sys::Uint8Array::from(ask.as_slice()).into()),
        redirect: RequestRedirect::Manual,
        ..RequestInit::default()
    };
    let request = Request::new_with_init(relay::ISSUER_URL, &init).ok()?;
    let mut answer = Fetch::Request(request)
        .send_with_signal(signal)
        .await
        .ok()?;
    let status = answer.status_code();
    let body = at_most(relay::ANSWER_MAX, answer.stream()).await?;
    Some((status, body))
}

/// The whole stream, or `None` past `max` bytes or when it breaks. No body reads as an empty one.
async fn at_most(max: usize, stream: Result<ByteStream>) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    let Ok(mut stream) = stream else {
        return Some(body);
    };
    while let Some(chunk) = stream.next().await {
        body.extend(chunk.ok()?);
        if body.len() > max {
            return None;
        }
    }
    Some(body)
}
