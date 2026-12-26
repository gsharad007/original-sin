//! What is sent back to a browser.

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

use crate::request::{Request, Span};

/// What every reply says: pages load nothing from elsewhere, are shown in
/// no other page, and tell no other site where they were.
const ALWAYS: &str = "Content-Security-Policy: default-src 'none'; script-src 'self'; \
    style-src 'self'; img-src 'self' data:; media-src 'self'; connect-src 'self'; \
    form-action 'self'; base-uri 'none'; frame-ancestors 'none'\r\n\
    X-Content-Type-Options: nosniff\r\n\
    Referrer-Policy: no-referrer\r\n";

/// Pictures never change under their address, so are asked for once.
const KEPT: &str = "private, max-age=31536000, immutable";
const FRESH: &str = "no-store";

pub(crate) struct Reply {
    status: &'static str,
    headers: Vec<(&'static str, Cow<'static, str>)>,
    length: u64,
    body: Box<dyn Read>,
}

impl Reply {
    fn new(kind: &'static str, bytes: Cow<'static, [u8]>) -> Self {
        let headers = vec![("Content-Type", kind.into()), ("Cache-Control", FRESH.into())];
        let length = u64::try_from(bytes.len()).unwrap_or(0);
        Self { status: "200 OK", headers, length, body: Box::new(Cursor::new(bytes)) }
    }

    /// A page, or a part of one.
    pub(crate) fn page(kind: &'static str, text: &'static str) -> Self {
        Self::new(kind, Cow::Borrowed(text.as_bytes()))
    }

    /// A page written for whoever asks.
    pub(crate) fn written(kind: &'static str, text: String) -> Self {
        Self::new(kind, Cow::Owned(text.into_bytes()))
    }

    pub(crate) fn json(text: String) -> Self {
        Self::written("application/json", text)
    }

    pub(crate) fn jpeg(bytes: Vec<u8>) -> Self {
        Self::new("image/jpeg", Cow::Owned(bytes)).with("Cache-Control", KEPT)
    }

    /// Why nothing else is sent, in words the page can show.
    pub(crate) fn refusal(status: &'static str, why: &'static str) -> Self {
        Self::page("text/plain; charset=utf-8", why).refused(status)
    }

    /// The same, sent as a refusal.
    pub(crate) fn refused(self, status: &'static str) -> Self {
        Self { status, ..self }
    }

    pub(crate) fn not_found() -> Self {
        Self::refusal("404 Not Found", "This is not here.")
    }

    /// Sends the browser to the first page, keeping the pass it was given.
    pub(crate) fn enter(pass: &str) -> Self {
        let sent = Self { status: "303 See Other", ..Self::page("text/plain", "") };
        sent.with("Location", "/").with("Set-Cookie", crate::request::keeping(pass))
    }

    /// The part of a file that is asked for, for a video to be watched from
    /// anywhere.
    pub(crate) fn file(mut file: File, request: &Request) -> io::Result<Self> {
        let whole = file.metadata()?.len();
        let (status, from, length) = spanned(request.span(whole), whole);
        file.seek(SeekFrom::Start(from))?;
        let headers = vec![("Accept-Ranges", "bytes".into()), ("Cache-Control", KEPT.into())];
        let reply = Self { status, headers, length, body: Box::new(file.take(length)) };
        Ok(reply.over(from, whole))
    }

    /// Says which part of the whole it is, unless it is all of it.
    fn over(self, from: u64, whole: u64) -> Self {
        let said = match self.status {
            "200 OK" => return self,
            _ if self.length == 0 => format!("bytes */{whole}"),
            _ => format!("bytes {from}-{}/{whole}", from + self.length - 1),
        };
        self.with("Content-Range", said)
    }

    /// The reply with this header, in place of any it had.
    pub(crate) fn with(mut self, name: &'static str, value: impl Into<Cow<'static, str>>) -> Self {
        self.headers.retain(|(had, _)| *had != name);
        self.headers.push((name, value.into()));
        self
    }

    /// Sends it, and says whether more may be asked on the same connection.
    pub(crate) fn send(mut self, to: &mut impl Write, stays: bool) -> io::Result<()> {
        let connection = if stays { "keep-alive" } else { "close" };
        write!(to, "{}Connection: {connection}\r\n\r\n", self.head())?;
        let sent = io::copy(&mut self.body, to)?;
        to.flush()?;
        if sent == self.length { Ok(()) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
    }

    /// What comes before the body, but for whether the connection stays.
    fn head(&self) -> String {
        let first = format!("HTTP/1.1 {}\r\n{ALWAYS}", self.status);
        let headers = self.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n"));
        headers.fold(first, |all, one| all + &one) + &format!("Content-Length: {}\r\n", self.length)
    }

    #[cfg(test)]
    pub(crate) fn sent(self) -> String {
        let mut out = Vec::new();
        self.send(&mut out, true).expect("sent");
        String::from_utf8_lossy(&out).into_owned()
    }
}

/// The status that goes with a part of a file, and where it is.
const fn spanned(span: Span, whole: u64) -> (&'static str, u64, u64) {
    match span {
        Span::All => ("200 OK", 0, whole),
        Span::Part(from, length) => ("206 Partial Content", from, length),
        Span::Outside => ("416 Range Not Satisfiable", 0, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(range: &str) -> Request {
        let text = format!("GET / HTTP/1.1\r\n{range}\r\n\r\n");
        Request::read(&mut text.as_bytes()).expect("read").expect("a request")
    }

    fn file(range: &str) -> String {
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("a.mp4");
        std::fs::write(&path, "0123456789").expect("write");
        Reply::file(File::open(path).expect("open"), &asked(range)).expect("a reply").sent()
    }

    #[test]
    fn a_page_is_sent_with_its_length_and_loads_nothing_from_elsewhere() {
        let sent = Reply::json("[1]".into()).sent();
        assert!(sent.starts_with("HTTP/1.1 200 OK\r\nContent-Security-Policy: default-src 'none'"));
        assert!(sent.contains("\r\nContent-Length: 3\r\n") && sent.ends_with("\r\n\r\n[1]"));
        assert!(sent.contains("Cache-Control: no-store"), "what is asked anew is not kept");
    }

    #[test]
    fn a_picture_is_kept_and_a_pass_too() {
        let sent = Reply::jpeg(vec![1]).sent();
        assert!(sent.contains("immutable") && !sent.contains("no-store"));
        let sent = Reply::enter("abc").sent();
        assert!(sent.starts_with("HTTP/1.1 303") && sent.contains("Location: /\r\n"));
        assert!(sent.contains("Set-Cookie: pass=abc; Path=/;") && sent.contains("HttpOnly"));
        assert!(sent.contains("SameSite=Lax"), "a link in web mail lets in at once");
    }

    #[test]
    fn a_file_is_sent_whole_or_in_part() {
        assert!(file("host: a").ends_with("\r\n\r\n0123456789"));
        let part = file("range: bytes=2-4");
        assert!(part.starts_with("HTTP/1.1 206") && part.ends_with("\r\n\r\n234"), "{part}");
        assert!(part.contains("Content-Range: bytes 2-4/10\r\n"));
        let none = file("range: bytes=10-");
        assert!(none.starts_with("HTTP/1.1 416") && none.contains("Content-Range: bytes */10\r\n"));
    }

    #[test]
    fn a_file_cut_short_while_it_is_sent_ends_the_connection() {
        let reply = Reply { length: 9, ..Reply::json("[1]".into()) };
        assert!(reply.send(&mut Vec::new(), true).is_err());
    }
}
