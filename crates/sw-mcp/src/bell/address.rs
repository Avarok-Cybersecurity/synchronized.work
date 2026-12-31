//! Where a bell is. Whoever knows the whole address knows half of what rings it, so only its
//! host is ever shown.

use std::net::IpAddr;

use reqwest::Url;

use super::secret::Secret;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    url: Secret,
    host: String,
    loopback: bool,
}

impl Address {
    /// Takes `https`, and `http` only to this machine itself. No error repeats the address.
    pub fn parse(text: &str) -> Result<Self, String> {
        let url = Url::parse(text.trim()).map_err(|e| format!("that is no web address: {e}"))?;
        let host = url.host_str().ok_or("the address names no host")?;
        let ip = host.trim_matches(['[', ']']).parse::<IpAddr>();
        let loopback = host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback());
        match url.scheme() {
            "https" => {}
            "http" if loopback => {}
            _ => return Err("the address has to begin with https://".into()),
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(
                "the address must not hold a user name or password; the key is asked for by itself"
                    .into(),
            );
        }
        let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
        Ok(Self {
            host: format!("{host}{port}"),
            loopback,
            url: Secret::new(url.as_str()),
        })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn is_loopback(&self) -> bool {
        self.loopback
    }

    /// The whole address: for the request and the owner-only file.
    pub(super) fn url(&self) -> &str {
        self.url.reveal()
    }
}
