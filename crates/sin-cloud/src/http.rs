//! The one door to the network, behind a trait so everything else can be
//! tested without it.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{TlsConfig, TlsProvider};

pub const USER_AGENT: &str = concat!(
    "OriginalSin/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/gsharad007/original-sin)"
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Empty,
    Form(Vec<(String, String)>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub bearer: Option<String>,
    pub body: Body,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self { url: url.into(), bearer: None, body: Body::Empty }
    }

    pub fn form(url: impl Into<String>, fields: &[(&str, &str)]) -> Self {
        let fields = fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        Self { url: url.into(), bearer: None, body: Body::Form(fields) }
    }

    #[must_use]
    pub fn with_bearer(mut self, token: &str) -> Self {
        self.bearer = Some(token.to_owned());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Network(String),
    Status(u16, String),
    Format(String),
    Io(String),
    Cancelled,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(why) => write!(f, "could not reach the server: {why}"),
            Self::Status(code, body) => {
                write!(f, "the server answered {code}: {}", first_line(body))
            }
            Self::Format(why) => write!(f, "unexpected answer: {why}"),
            Self::Io(why) => write!(f, "could not save: {why}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default().trim()
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// Sends requests. `fetch` returns a whole small body; `stream` writes a
/// possibly huge body into `sink`.
pub trait Transport: Send + Sync {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure>;
    fn stream(&self, request: &Request, sink: &mut dyn Write) -> Result<u64, Failure>;
}

pub struct Web {
    agent: ureq::Agent,
}

impl Default for Web {
    fn default() -> Self {
        #[expect(
            deprecated,
            reason = "the post-quantum provider needs aws-lc, whose licence and C build we avoid"
        )]
        let crypto = Arc::new(rustls::crypto::ring::default_provider());
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(crypto)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(USER_AGENT)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .build();
        Self { agent: config.new_agent() }
    }
}

const SMALL_BODY_LIMIT: u64 = 64 * 1024 * 1024;

impl Web {
    fn call(&self, request: &Request) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        let bearer = request.bearer.as_ref().map(|token| format!("Bearer {token}"));
        match &request.body {
            Body::Empty => bearer.map_or_else(
                || self.agent.get(&request.url).call(),
                |value| self.agent.get(&request.url).header("Authorization", value).call(),
            ),
            Body::Form(fields) => {
                let call = self.agent.post(&request.url);
                let call = match bearer {
                    Some(value) => call.header("Authorization", value),
                    None => call,
                };
                call.send_form(fields.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            }
        }
    }

    fn send(&self, request: &Request) -> Result<ureq::http::Response<ureq::Body>, Failure> {
        let mut response = self.call(request).map_err(|e| Failure::Network(e.to_string()))?;
        let status = response.status().as_u16();
        if status >= 400 {
            let body = response.body_mut().read_to_string().unwrap_or_default();
            return Err(Failure::Status(status, body));
        }
        Ok(response)
    }
}

impl Transport for Web {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        let mut response = self.send(request)?;
        let body = response.body_mut().with_config().limit(SMALL_BODY_LIMIT);
        body.read_to_vec().map_err(|e| Failure::Network(e.to_string()))
    }

    fn stream(&self, request: &Request, sink: &mut dyn Write) -> Result<u64, Failure> {
        let mut response = self.send(request)?;
        let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
        Ok(io::copy(&mut reader as &mut dyn Read, sink)?)
    }
}

/// Percent-encodes a URL component (RFC 3986 unreserved characters pass).
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = bytes.get(at + 1..at + 3).and_then(|h| std::str::from_utf8(h).ok());
        let escaped = escaped.and_then(|h| u8::from_str_radix(h, 16).ok()).filter(|_| byte == b'%');
        let (value, width) = match (byte, escaped) {
            (_, Some(value)) => (value, 3),
            (b'+', None) => (b' ', 1),
            (other, None) => (other, 1),
        };
        out.push(value);
        at += width;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_survive_encoding() {
        let text = "a b&c=d/é~";
        assert_eq!(encode(text), "a%20b%26c%3Dd%2F%C3%A9~");
        assert_eq!(decode(&encode(text)), text);
        assert_eq!(decode("a+b%2"), "a b%2");
    }

    #[test]
    fn requests_are_built_as_asked() {
        let request = Request::form("https://x", &[("a", "1")]).with_bearer("t");
        assert_eq!(request.bearer.as_deref(), Some("t"));
        assert_eq!(request.body, Body::Form(vec![("a".into(), "1".into())]));
        assert_eq!(Request::get("https://y").body, Body::Empty);
    }

    #[test]
    fn failures_read_as_sentences() {
        assert_eq!(
            Failure::Status(403, "denied\nmore".into()).to_string(),
            "the server answered 403: denied"
        );
        assert!(Failure::from(io::Error::other("disk")).to_string().contains("disk"));
        assert_eq!(Failure::Cancelled.to_string(), "cancelled");
        assert!(Failure::Network("dns".into()).to_string().contains("dns"));
        assert!(Failure::Format("json".into()).to_string().contains("json"));
        assert!(USER_AGENT.starts_with("OriginalSin/"));
        drop(Web::default());
    }
}
