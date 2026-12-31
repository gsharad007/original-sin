//! The one door to the network, behind a trait so everything else can be
//! tested without it.

use std::fs::File;
use std::io::{self, Cursor, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sin_cast::SaturatingFrom;
use ureq::SendBody;
use ureq::tls::{TlsConfig, TlsProvider};

/// The User-Agent every request sends: the app, its version and where to
/// learn about it.
pub const USER_AGENT: &str = concat!(
    "OriginalSin/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/gsharad007/original-sin)"
);

/// What a request sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// Nothing, sent with a GET.
    Empty,
    /// Nothing, sent with a DELETE to take away what is there.
    Delete,
    /// Form fields, URL-encoded, sent with a POST.
    Form(Vec<(String, String)>),
    /// JSON, sent with a POST.
    Json(String),
    /// JSON, sent with a PATCH to change what is there.
    Patch(String),
    /// A file's description in JSON, then the file, sent with a POST as one
    /// `multipart/related` body.
    Related {
        /// The file's description, in JSON.
        metadata: String,
        /// The file's MIME type.
        mime: String,
        /// The file.
        content: Content,
    },
}

/// What an upload sends: a copy made in memory, or a file read as it is
/// sent.
#[derive(Clone, PartialEq, Eq)]
pub enum Content {
    /// Bytes held in memory.
    Bytes(Arc<[u8]>),
    /// The file at this path.
    File(PathBuf),
}

impl Content {
    /// How long it is, and a reader of it from the start.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be opened.
    pub fn open(&self) -> io::Result<(u64, Box<dyn Read + Send>)> {
        match self {
            Self::Bytes(bytes) => {
                Ok((u64::saturating_from(bytes.len()), Box::new(Cursor::new(Arc::clone(bytes)))))
            }
            Self::File(path) => {
                let file = File::open(path)?;
                Ok((file.metadata()?.len(), Box::new(file)))
            }
        }
    }
}

impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bytes(bytes) => write!(f, "Bytes({} bytes)", bytes.len()),
            Self::File(path) => write!(f, "File({})", path.display()),
        }
    }
}

/// One HTTP request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Where it goes.
    pub url: String,
    /// The OAuth access token sent with it, if any.
    pub bearer: Option<String>,
    /// What it sends.
    pub body: Body,
}

impl Request {
    /// A GET of `url`.
    pub fn get(url: impl Into<String>) -> Self {
        Self { url: url.into(), bearer: None, body: Body::Empty }
    }

    /// A DELETE of `url`.
    pub fn delete(url: impl Into<String>) -> Self {
        Self { url: url.into(), bearer: None, body: Body::Delete }
    }

    /// A POST of these form fields to `url`.
    pub fn form(url: impl Into<String>, fields: &[(&str, &str)]) -> Self {
        let fields = fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        Self { url: url.into(), bearer: None, body: Body::Form(fields) }
    }

    /// A POST of this JSON to `url`.
    pub fn json(url: impl Into<String>, json: String) -> Self {
        Self { url: url.into(), bearer: None, body: Body::Json(json) }
    }

    /// A PATCH of this JSON to `url`.
    pub fn patch(url: impl Into<String>, json: String) -> Self {
        Self { url: url.into(), bearer: None, body: Body::Patch(json) }
    }

    /// A POST to `url` of a file's JSON description and then the file, of
    /// type `mime`.
    pub fn related(url: impl Into<String>, metadata: String, mime: &str, content: Content) -> Self {
        let body = Body::Related { metadata, mime: mime.to_owned(), content };
        Self { url: url.into(), bearer: None, body }
    }

    /// The request, sent with this OAuth access token.
    #[must_use]
    pub fn with_bearer(mut self, token: &str) -> Self {
        self.bearer = Some(token.to_owned());
        self
    }
}

/// Why a request failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The server could not be reached.
    Network(String),
    /// The server answered with this error status and body.
    Status(u16, String),
    /// The server's answer was not what was expected.
    Format(String),
    /// A file could not be read or written.
    Io(String),
    /// The user stopped the work.
    Cancelled,
    /// The user did not finish signing in within the time given.
    Late,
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
            Self::Late => f.write_str("the sign-in was not finished in the browser in time"),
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
    /// The body of the answer to `request`, kept in memory.
    ///
    /// # Errors
    ///
    /// Fails when the server cannot be reached or answers with an error.
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure>;
    /// Writes the body of the answer to `request` into `sink`, and says how long it was.
    ///
    /// # Errors
    ///
    /// Fails when the server cannot be reached, answers with an error, or the sink refuses it.
    fn stream(&self, request: &Request, sink: &mut dyn Write) -> Result<u64, Failure> {
        let body = self.fetch(request)?;
        sink.write_all(&body)?;
        Ok(u64::saturating_from(body.len()))
    }
}

/// The real network, over HTTPS.
pub struct Web {
    agent: ureq::Agent,
}

/// How long a connection may go without a byte moving before the request
/// fails: a network that went away leaves it silent, not closed.
const SILENCE: Duration = Duration::from_mins(1);

impl Default for Web {
    fn default() -> Self {
        Self::giving_up_after(SILENCE)
    }
}

impl Web {
    /// A request that sends nothing but itself.
    fn bare(&self, request: &Request) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        if request.body == Body::Delete {
            return self.agent.delete(&request.url);
        }
        self.agent.get(&request.url)
    }

    fn giving_up_after(silence: Duration) -> Self {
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
            .timeout_per_read(Some(silence))
            .timeout_per_write(Some(silence))
            .build();
        Self { agent: config.new_agent() }
    }
}

const SMALL_BODY_LIMIT: u64 = 64 * 1024 * 1024;

type Answer = Result<ureq::http::Response<ureq::Body>, Failure>;

#[expect(clippy::needless_pass_by_value, reason = "it is handed to map_err")]
fn network(error: ureq::Error) -> Failure {
    Failure::Network(error.to_string())
}

impl Web {
    fn call(&self, request: &Request) -> Answer {
        let bearer = request.bearer.as_ref().map(|token| format!("Bearer {token}"));
        if matches!(request.body, Body::Empty | Body::Delete) {
            let call = self.bare(request);
            let call = match bearer {
                Some(value) => call.header("Authorization", value),
                None => call,
            };
            return call.call().map_err(network);
        }
        let call = if matches!(request.body, Body::Patch(_)) {
            self.agent.patch(&request.url)
        } else {
            self.agent.post(&request.url)
        };
        let call = match bearer {
            Some(value) => call.header("Authorization", value),
            None => call,
        };
        post(call, &request.body)
    }

    fn send(&self, request: &Request) -> Answer {
        let mut response = self.call(request)?;
        let status = response.status().as_u16();
        if status >= 400 {
            let body = response.body_mut().read_to_string().unwrap_or_default();
            return Err(Failure::Status(status, body));
        }
        Ok(response)
    }
}

/// Sends a POST with its body: a form, JSON, or a file with its
/// description, which is read as it is sent.
fn post(call: ureq::RequestBuilder<ureq::typestate::WithBody>, body: &Body) -> Answer {
    match body {
        Body::Form(fields) => {
            call.send_form(fields.iter().map(|(k, v)| (k.as_str(), v.as_str()))).map_err(network)
        }
        Body::Json(json) | Body::Patch(json) => call
            .header("Content-Type", "application/json; charset=UTF-8")
            .send(json.as_str())
            .map_err(network),
        Body::Related { metadata, mime, content } => related_post(call, metadata, mime, content),
        Body::Empty | Body::Delete => call.send_empty().map_err(network),
    }
}

/// Sends a file after its description, read as it goes, with its length
/// said first.
fn related_post(
    call: ureq::RequestBuilder<ureq::typestate::WithBody>,
    metadata: &str,
    mime: &str,
    content: &Content,
) -> Answer {
    let boundary = crate::oauth::random_text(24)?;
    let (head, tail) = related(metadata, mime, &boundary);
    let (length, file) = content.open()?;
    let total = u64::saturating_from(head.len()) + length + u64::saturating_from(tail.len());
    let body = Cursor::new(head).chain(file).chain(Cursor::new(tail));
    call.header("Content-Type", format!("multipart/related; boundary={boundary}"))
        .header("Content-Length", total.to_string())
        .send(SendBody::from_owned_reader(body))
        .map_err(network)
}

/// What goes before and after a file in a related upload: its description
/// in JSON, and the headers of each part.
fn related(metadata: &str, mime: &str, boundary: &str) -> (String, String) {
    let head = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
            --{boundary}\r\nContent-Type: {mime}\r\n\r\n"
    );
    (head, format!("\r\n--{boundary}--\r\n"))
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
        pour(&mut reader, sink)
    }
}

/// Copies all of `source` into `sink`, telling a network that failed from
/// a sink that did.
fn pour(source: &mut dyn Read, sink: &mut dyn Write) -> Result<u64, Failure> {
    let mut buffer = vec![0; 1 << 16];
    let mut poured = 0;
    loop {
        let count = match source.read(&mut buffer) {
            Ok(0) => return Ok(poured),
            Ok(count) => count,
            Err(why) if why.kind() == io::ErrorKind::Interrupted => continue,
            Err(why) => return Err(Failure::Network(why.to_string())),
        };
        sink.write_all(buffer.get(..count).unwrap_or_default())?;
        poured += u64::saturating_from(count);
    }
}

/// Percent-encodes a URL component (RFC 3986 unreserved characters pass).
#[must_use]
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

/// The text with each `%` escape and `+` decoded, as a URL query writes it.
#[must_use]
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
mod tests;
