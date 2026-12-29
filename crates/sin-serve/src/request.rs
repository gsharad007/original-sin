//! What a browser asks for, read off the connection.

use std::collections::HashMap;
use std::io::{self, BufRead, Read};

use sin_cloud::http::decode;

/// The most bytes that may come before what is sent.
const HEAD: u64 = 16 * 1024;
/// What the pass is kept as.
const COOKIE: &str = "pass";

/// One request, without what it sends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    asked: HashMap<String, String>,
    headers: HashMap<String, String>,
}

/// Which bytes of a file are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    All,
    /// From this byte, this many.
    Part(u64, u64),
    /// None the file has.
    Outside,
}

impl Request {
    /// The next request, or none once the browser has hung up.
    pub(crate) fn read(from: &mut impl BufRead) -> io::Result<Option<Self>> {
        let gone = from.fill_buf()?.is_empty();
        if gone { Ok(None) } else { Self::follow(&mut from.take(HEAD)).map(Some) }
    }

    fn follow(head: &mut impl BufRead) -> io::Result<Self> {
        let mut request = Self::opened(&line(head)?).ok_or_else(broken)?;
        let mut text = line(head)?;
        while !text.is_empty() {
            request.hear(&text).ok_or_else(broken)?;
            text = line(head)?;
        }
        Ok(request)
    }

    /// A request that says no more than its first line.
    fn opened(first: &str) -> Option<Self> {
        let (method, rest) = first.split_once(' ')?;
        let target = rest.strip_suffix(" HTTP/1.1").or_else(|| rest.strip_suffix(" HTTP/1.0"))?;
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let asked = query.split('&').filter_map(|pair| pair.split_once('='));
        let asked = asked.map(|(name, value)| (decode(name), decode(value))).collect();
        Some(Self { method: method.into(), path: path.into(), asked, ..Self::default() })
    }

    fn hear(&mut self, text: &str) -> Option<()> {
        let (name, value) = text.split_once(':')?;
        let name = name.trim().to_ascii_lowercase();
        self.headers.insert(name, value.trim().to_owned()).is_none().then_some(())
    }

    /// What the address says of this, after its question mark.
    pub(crate) fn asked(&self, name: &str) -> Option<&str> {
        self.asked.get(name).map(String::as_str)
    }

    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// The pass the device keeps, if it was let in before.
    pub(crate) fn pass(&self) -> Option<&str> {
        let mut pairs = self.header("cookie")?.split(';').filter_map(|pair| pair.split_once('='));
        pairs.find(|(name, _)| name.trim() == COOKIE).map(|(_, pass)| pass.trim())
    }

    /// How many bytes follow the request; none if it does not say in a way
    /// that is understood.
    pub(crate) fn length(&self) -> Option<u64> {
        let known = self.header("transfer-encoding").is_none();
        known.then(|| self.header("content-length").unwrap_or("0").parse().ok()).flatten()
    }

    /// Whether the browser means to ask for more.
    pub(crate) fn stays(&self) -> bool {
        self.header("connection").is_none_or(|said| !said.eq_ignore_ascii_case("close"))
    }

    /// Which bytes of a file of `length` are asked for.
    pub(crate) fn span(&self, length: u64) -> Span {
        self.header("range").and_then(|said| part(said, length)).unwrap_or(Span::All)
    }
}

/// What a browser is told to keep as its pass, for a year. It is sent when
/// a link elsewhere leads here, but not with what other pages ask.
pub(crate) fn keeping(pass: &str) -> String {
    format!("{COOKIE}={pass}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax")
}

/// Which bytes `bytes=2-4`, `bytes=2-` or `bytes=-3` asks for; none if it
/// is not understood.
fn part(said: &str, length: u64) -> Option<Span> {
    let (from, to) = said.strip_prefix("bytes=")?.split_once('-')?;
    if from.is_empty() {
        let last = to.parse().ok().filter(|last| *last > 0)?;
        return Some(within(length.saturating_sub(last), u64::MAX, length));
    }
    let to = if to.is_empty() { u64::MAX } else { to.parse().ok()? };
    Some(within(from.parse().ok()?, to, length))
}

const fn within(from: u64, to: u64, length: u64) -> Span {
    if from > to || from >= length {
        return Span::Outside;
    }
    let end = if to < length { to + 1 } else { length };
    Span::Part(from, end - from)
}

/// The next line, without its end.
fn line(from: &mut impl BufRead) -> io::Result<String> {
    let mut bytes = Vec::new();
    let _count = from.read_until(b'\n', &mut bytes)?;
    bytes.pop_if(|last| *last == b'\n').ok_or_else(broken)?;
    let _return = bytes.pop_if(|last| *last == b'\r');
    String::from_utf8(bytes).map_err(|_| broken())
}

fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not a request")
}

#[cfg(test)]
mod tests;
