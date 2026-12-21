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

type Answer = Result<ureq::http::Response<ureq::Body>, Failure>;

#[expect(clippy::needless_pass_by_value, reason = "it is handed to map_err")]
fn network(error: ureq::Error) -> Failure {
    Failure::Network(error.to_string())
}

impl Web {
    fn call(&self, request: &Request) -> Answer {
        let bearer = request.bearer.as_ref().map(|token| format!("Bearer {token}"));
        if request.body == Body::Empty {
            let call = self.agent.get(&request.url);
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
        Body::Empty => call.send_empty().map_err(network),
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
        let source: &mut dyn Read = &mut reader;
        Ok(io::copy(source, sink)?)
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
mod tests {
    use super::*;

    #[test]
    fn components_survive_encoding() {
        let text = "a b&c=d/\u{e9}~";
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

    /// Answers one request on a local port with `{}`, and hands back the
    /// request as it arrived.
    fn serve_once() -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a request");
            let mut seen = Vec::new();
            let mut buffer = [0u8; 4096];
            while !complete(&seen) {
                match stream.read(&mut buffer).expect("read") {
                    0 => break,
                    read => seen.extend_from_slice(&buffer[..read]),
                }
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").expect("answer");
            String::from_utf8_lossy(&seen).into_owned()
        });
        (address, served)
    }

    /// Whether a request has arrived in full, by its `Content-Length`.
    fn complete(seen: &[u8]) -> bool {
        let text = String::from_utf8_lossy(seen);
        let Some((head, body)) = text.split_once("\r\n\r\n") else { return false };
        let length = head.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse().ok())?
        });
        length.is_none_or(|length: usize| body.len() >= length)
    }

    #[test]
    fn a_file_goes_up_with_its_description_as_one_related_body() {
        let (address, served) = serve_once();
        let content = Content::Bytes(Arc::from(&b"hello"[..]));
        let request = Request::related(
            format!("{address}/up"),
            "{\"name\":\"a\"}".into(),
            "image/jpeg",
            content,
        )
        .with_bearer("t");
        assert_eq!(Web::default().fetch(&request).expect("answered"), b"{}");
        let seen = served.join().expect("served");
        let boundary = seen.split_once("boundary=").and_then(|(_, rest)| rest.lines().next());
        let boundary = boundary.expect("a boundary").trim();
        let (head, tail) = related("{\"name\":\"a\"}", "image/jpeg", boundary);
        let body = format!("{head}hello{tail}");
        assert!(seen.ends_with(&body), "{seen}");
        assert!(seen.to_ascii_lowercase().contains(&format!("content-length: {}", body.len())));
        assert!(seen.contains("Bearer t") && seen.starts_with("POST /up "));
    }

    #[test]
    fn json_and_files_on_disk_are_sent_as_they_are() {
        let (address, served) = serve_once();
        let request = Request::json(format!("{address}/new"), "{\"name\":\"Trip\"}".into());
        assert_eq!(Web::default().fetch(&request).expect("answered"), b"{}");
        let seen = served.join().expect("served");
        assert!(seen.to_ascii_lowercase().contains("content-type: application/json"));
        assert!(seen.ends_with("{\"name\":\"Trip\"}"));
        let folder = tempfile::tempdir().expect("temp");
        std::fs::write(folder.path().join("a"), b"abc").expect("write");
        let (length, mut reader) = Content::File(folder.path().join("a")).open().expect("open");
        let mut read = String::new();
        reader.read_to_string(&mut read).expect("read");
        assert_eq!((length, read.as_str()), (3, "abc"));
        assert!(Content::File(folder.path().join("gone")).open().is_err());
        let debug = format!("{:?}", Content::Bytes(Arc::from(&[0u8; 9][..])));
        assert_eq!(debug, "Bytes(9 bytes)");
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
