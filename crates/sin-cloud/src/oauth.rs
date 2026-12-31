//! Google sign-in for a desktop app.
//!
//! The browser opens Google's page, Google sends the browser back to a port on
//! this computer, and the code it carries is swapped for tokens. PKCE means an
//! intercepted code is useless.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::http::{Failure, Request, Transport, decode, encode};

const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
/// Reading all of Drive, and adding files to it: a file added can be
/// read and changed again, but nothing else in Drive can be changed.
pub const DRIVE: &str =
    "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file";
/// How long a connection has to say what it wants.
const PATIENCE: Duration = Duration::from_secs(1);
/// The most bytes read of what it says.
const LONGEST: u64 = 16_384;
const DONE_PAGE: &str = "<!doctype html><title>Original Sin</title><body style=\"font:16px sans-serif;margin:3em\"><h2>Signed in</h2><p>You can close this tab and go back to Original Sin.</p>";

/// The OAuth client the user created in Google Cloud ("Desktop app" type).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Client {
    /// The client ID.
    pub id: String,
    /// The client secret.
    pub secret: String,
}

impl Client {
    /// Whether a client ID has been given.
    #[must_use]
    pub fn is_set(&self) -> bool {
        !self.id.trim().is_empty()
    }
}

/// The tokens Google gives on sign-in or refresh.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Tokens {
    /// The token sent with each request.
    pub access_token: String,
    /// The token that gets a new access token without signing in again;
    /// Google gives one only on sign-in.
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// How many seconds the access token lasts.
    #[serde(default)]
    pub expires_in: Option<u64>,
}

/// A sign-in waiting for the browser to come back to this computer.
pub struct Pending {
    listener: TcpListener,
    verifier: String,
    state: String,
    redirect: String,
}

pub(crate) fn random_text(bytes: usize) -> Result<String, Failure> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|e| Failure::Io(e.to_string()))?;
    Ok(base64_url(&buffer))
}

/// Base64 with the URL alphabet and no padding, as PKCE asks.
#[must_use]
pub fn base64_url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 2);
    for chunk in bytes.chunks(3) {
        let group =
            chunk.iter().enumerate().fold(0u32, |acc, (i, b)| acc | u32::from(*b) << (16 - 8 * i));
        let digits = chunk.len() + 1;
        for index in 0..digits {
            let sextet = (group >> (18 - 6 * index)) & 63;
            out.extend(ALPHABET.get(usize::try_from(sextet).unwrap_or(0)).copied().map(char::from));
        }
    }
    out
}

/// The PKCE code challenge of `verifier`: its SHA-256, in URL-safe base64.
#[must_use]
pub fn challenge(verifier: &str) -> String {
    base64_url(&Sha256::digest(verifier.as_bytes()))
}

impl Pending {
    /// Starts listening and returns the page the user must open in a browser.
    ///
    /// # Errors
    ///
    /// Fails when no local port can be listened on.
    pub fn begin(client: &Client, scope: &str) -> Result<(Self, String), Failure> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let (verifier, state) = (random_text(48)?, random_text(16)?);
        let query = [
            ("client_id", client.id.trim()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", scope),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ];
        let url = format!("{AUTH}?{}", query_string(&query));
        Ok((Self { listener, verifier, state, redirect }, url))
    }

    /// Waits for the browser to come back, then swaps the code for tokens.
    ///
    /// # Errors
    ///
    /// Fails when the browser does not come back in time or `stop` is set
    /// first, or Google refuses the code.
    pub fn finish(
        self,
        transport: &dyn Transport,
        client: &Client,
        (wait, stop): (Duration, &AtomicBool),
    ) -> Result<Tokens, Failure> {
        let code = self.receive(wait, stop)?;
        let fields = [
            ("code", code.as_str()),
            ("client_id", client.id.trim()),
            ("client_secret", client.secret.trim()),
            ("redirect_uri", &self.redirect),
            ("grant_type", "authorization_code"),
            ("code_verifier", &self.verifier),
        ];
        parse_tokens(&transport.fetch(&Request::form(TOKEN, &fields))?)
    }

    fn receive(&self, wait: Duration, stop: &AtomicBool) -> Result<String, Failure> {
        self.listener.set_nonblocking(true)?;
        let deadline = crate::clock::instant() + wait;
        let is_waiting = || !stop.load(Ordering::Relaxed) && crate::clock::instant() < deadline;
        while is_waiting() {
            if let Some(code) = self.accept_once()? {
                return Ok(code);
            }
        }
        Err(if stop.load(Ordering::Relaxed) { Failure::Cancelled } else { Failure::Late })
    }

    /// The code from one browser that called back, or none after a short
    /// wait when none has.
    fn accept_once(&self) -> Result<Option<String>, Failure> {
        match self.listener.accept() {
            Ok((stream, _)) => self.answer(&stream),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// The code a browser brings, if it does. Browsers also open connections
    /// they may never use, so one that says nothing in time, or breaks, is
    /// left for the next.
    fn answer(&self, mut stream: &TcpStream) -> Result<Option<String>, Failure> {
        let Ok(line) = request_line(stream) else { return Ok(None) };
        let found = code_from_request(&line, &self.state);
        let page = match &found {
            Ok(_) => DONE_PAGE.to_owned(),
            Err(why) => format!("<!doctype html><body style=\"font:16px sans-serif\"><p>{why}</p>"),
        };
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        drop(stream.write_all(reply.as_bytes()));
        match found {
            Ok(code) => Ok(Some(code)),
            Err(Failure::Status(..)) => Ok(None),
            Err(other) => Err(other),
        }
    }
}

/// The first line a browser sends.
fn request_line(stream: &TcpStream) -> std::io::Result<String> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut line = String::new();
    BufReader::new(stream).take(LONGEST).read_line(&mut line)?;
    Ok(line)
}

fn query_string(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}

/// The code in `GET /?code=..&state=.. HTTP/1.1`, if the state is ours.
///
/// # Errors
///
/// Fails when the request is not one the sign-in sent, or carries no code.
pub fn code_from_request(line: &str, state: &str) -> Result<String, Failure> {
    let target = line.split_whitespace().nth(1).unwrap_or_default();
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or_default();
    let pairs: Vec<(String, String)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect();
    let get = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    if let Some(error) = get("error") {
        return Err(Failure::Format(format!("Google refused the sign-in: {error}")));
    }
    match (get("code"), get("state")) {
        (Some(code), Some(given)) if given == state => Ok(code),
        (Some(_), _) => {
            Err(Failure::Format("the sign-in answer did not match this request".into()))
        }
        _ => Err(Failure::Status(404, "not the sign-in answer".into())),
    }
}

/// Swaps the refresh token for new tokens.
///
/// # Errors
///
/// Fails when Google refuses the token or cannot be reached.
pub fn refresh(
    transport: &dyn Transport,
    client: &Client,
    refresh_token: &str,
) -> Result<Tokens, Failure> {
    let fields = [
        ("client_id", client.id.trim()),
        ("client_secret", client.secret.trim()),
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
    ];
    let mut tokens = parse_tokens(&transport.fetch(&Request::form(TOKEN, &fields))?)?;
    tokens.refresh_token = tokens.refresh_token.or_else(|| Some(refresh_token.to_owned()));
    Ok(tokens)
}

/// Tokens that refresh themselves shortly before they run out.
#[derive(Clone, Debug)]
pub struct Session {
    client: Client,
    tokens: Tokens,
    expires: Instant,
}

impl Session {
    /// A session with these tokens, the access token lasting as long as they
    /// say, or an hour.
    #[must_use]
    pub fn new(client: Client, tokens: Tokens) -> Self {
        let expires =
            crate::clock::instant() + Duration::from_secs(tokens.expires_in.unwrap_or(3600));
        Self { client, tokens, expires }
    }

    /// A session from a refresh token saved before, refreshed now.
    ///
    /// # Errors
    ///
    /// Fails when Google refuses the token or cannot be reached.
    pub fn resume(
        transport: &dyn Transport,
        client: Client,
        refresh_token: &str,
    ) -> Result<Self, Failure> {
        let tokens = refresh(transport, &client, refresh_token)?;
        Ok(Self::new(client, tokens))
    }

    /// The refresh token, to save for next time, if Google gave one.
    #[must_use]
    pub fn refresh_token(&self) -> Option<&str> {
        self.tokens.refresh_token.as_deref()
    }

    /// A usable access token, refreshed first when it is about to expire.
    ///
    /// # Errors
    ///
    /// Fails when the refresh fails.
    pub fn access(&mut self, transport: &dyn Transport) -> Result<String, Failure> {
        if crate::clock::instant() + Duration::from_mins(1) >= self.expires {
            self.renew(transport)?;
        }
        Ok(self.tokens.access_token.clone())
    }

    /// Refreshes now, as after a 401.
    ///
    /// # Errors
    ///
    /// Fails when Google refuses the token or cannot be reached.
    pub fn renew(&mut self, transport: &dyn Transport) -> Result<(), Failure> {
        let Some(refresh_token) = self.tokens.refresh_token.clone() else {
            return Err(Failure::Status(401, "signed out: sign in to Google again".into()));
        };
        *self = Self::new(self.client.clone(), refresh(transport, &self.client, &refresh_token)?);
        Ok(())
    }
}

fn parse_tokens(body: &[u8]) -> Result<Tokens, Failure> {
    serde_json::from_slice(body).map_err(|e| Failure::Format(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Script;

    #[test]
    fn base64_matches_the_rfc_examples() {
        assert_eq!(base64_url(b""), "");
        assert_eq!(base64_url(b"f"), "Zg");
        assert_eq!(base64_url(b"fo"), "Zm8");
        assert_eq!(base64_url(b"foo"), "Zm9v");
        assert_eq!(base64_url(&[0xFB, 0xFF]), "-_8");
    }

    #[test]
    fn the_challenge_is_the_rfc_7636_example() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(challenge(verifier), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn the_code_is_taken_only_from_our_own_answer() {
        let ours = "GET /?state=s1&code=4%2Fabc&scope=x HTTP/1.1";
        assert_eq!(code_from_request(ours, "s1"), Ok("4/abc".to_owned()));
        assert!(matches!(code_from_request(ours, "other"), Err(Failure::Format(_))));
        assert!(matches!(
            code_from_request("GET /?error=access_denied HTTP/1.1", "s1"),
            Err(Failure::Format(_))
        ));
        assert!(matches!(
            code_from_request("GET /favicon.ico HTTP/1.1", "s1"),
            Err(Failure::Status(..))
        ));
    }

    /// A browser that first asks for a favicon, then follows the redirect.
    fn browse(redirect: String, state: String) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let address = redirect.trim_start_matches("http://");
            let mut favicon = TcpStream::connect(address).expect("connect");
            favicon.write_all(b"GET /favicon.ico HTTP/1.1\r\n\r\n").expect("send");
            let mut stream = TcpStream::connect(address).expect("connect");
            let line = format!("GET /?code=c0de&state={state} HTTP/1.1\r\n\r\n");
            stream.write_all(line.as_bytes()).expect("send");
        })
    }

    #[test]
    fn a_whole_sign_in_round_trip_works_locally() {
        let client = Client { id: "id".into(), secret: "secret".into() };
        let (pending, url) = Pending::begin(&client, DRIVE).expect("begin");
        assert!(url.starts_with(AUTH) && url.contains("code_challenge_method=S256"));
        let state =
            url.split("state=").nth(1).and_then(|s| s.split('&').next()).expect("state").to_owned();
        let browser = browse(pending.redirect.clone(), state);
        let script = Script::new(&[(
            TOKEN,
            r#"{"access_token":"a","refresh_token":"r","expires_in":3600}"#,
        )]);
        let waiting = (Duration::from_secs(10), &AtomicBool::new(false));
        let tokens = pending.finish(&script, &client, waiting).expect("tokens");
        browser.join().expect("browser");
        assert_eq!(tokens.access_token, "a");
        assert!(script.sent().iter().any(|r| format!("{r:?}").contains("c0de")));
    }

    #[test]
    fn waiting_too_long_or_stopping_gives_up() {
        for (stopped, why) in [(false, Failure::Late), (true, Failure::Cancelled)] {
            let (pending, _) = Pending::begin(&Client::default(), DRIVE).expect("begin");
            let waiting = (Duration::from_millis(150), &AtomicBool::new(stopped));
            let result = pending.finish(&Script::new(&[]), &Client::default(), waiting);
            assert_eq!(result, Err(why));
        }
        assert!(!Client::default().is_set());
    }

    #[test]
    fn connections_that_say_nothing_or_break_are_passed_over() {
        let (pending, _) = Pending::begin(&Client::default(), DRIVE).expect("begin");
        let address = pending.redirect.trim_start_matches("http://").to_owned();
        let idle = TcpStream::connect(&address).expect("connect");
        drop(TcpStream::connect(&address).expect("connect"));
        let state = pending.state.clone();
        let browser = browse(pending.redirect.clone(), state);
        let code = pending.receive(Duration::from_secs(20), &AtomicBool::new(false));
        browser.join().expect("browser");
        assert_eq!(code, Ok("c0de".to_owned()));
        drop(idle);
    }

    #[test]
    fn a_session_renews_itself_before_expiry() {
        let script = Script::new(&[(TOKEN, r#"{"access_token":"fresh","expires_in":3600}"#)]);
        let stale = Tokens {
            access_token: "old".into(),
            refresh_token: Some("r".into()),
            expires_in: Some(0),
        };
        let mut session = Session::new(Client::default(), stale);
        assert_eq!(session.access(&script), Ok("fresh".to_owned()));
        assert_eq!(session.access(&script), Ok("fresh".to_owned()));
        assert_eq!(script.sent().len(), 1);
        assert_eq!(session.refresh_token(), Some("r"));
        let resumed = Session::resume(&script, Client::default(), "r").expect("resume");
        assert_eq!(resumed.refresh_token(), Some("r"));
    }

    #[test]
    fn a_session_without_a_refresh_token_asks_to_sign_in() {
        let tokens = Tokens { access_token: "a".into(), refresh_token: None, expires_in: Some(0) };
        let mut session = Session::new(Client::default(), tokens);
        assert!(matches!(session.access(&Script::new(&[])), Err(Failure::Status(401, _))));
    }

    #[test]
    fn refreshing_keeps_the_refresh_token() {
        let script = Script::new(&[(TOKEN, r#"{"access_token":"new"}"#)]);
        let tokens = refresh(&script, &Client::default(), "keep").expect("refresh");
        assert_eq!(
            (tokens.access_token.as_str(), tokens.refresh_token.as_deref()),
            ("new", Some("keep"))
        );
        let broken = Script::new(&[(TOKEN, "not json")]);
        assert!(matches!(refresh(&broken, &Client::default(), "x"), Err(Failure::Format(_))));
    }
}
