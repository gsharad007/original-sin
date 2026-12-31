use std::net::{TcpListener, TcpStream};
use std::thread::JoinHandle;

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

/// Lets `answer` answer one request on a local port, and hands back what
/// it gives.
fn serve<T: Send + 'static>(
    answer: impl FnOnce(TcpStream) -> T + Send + 'static,
) -> (String, JoinHandle<T>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    (address, std::thread::spawn(move || answer(listener.accept().expect("a request").0)))
}

/// Answers one request on a local port with `{}`, and hands back the
/// request as it arrived.
fn serve_once() -> (String, JoinHandle<String>) {
    serve(|mut stream| {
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
    })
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
    let request =
        Request::related(format!("{address}/up"), "{\"name\":\"a\"}".into(), "image/jpeg", content)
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
fn taking_away_is_a_delete_with_no_body() {
    let (address, served) = serve_once();
    let request = Request::delete(format!("{address}/permissions/P")).with_bearer("t");
    drop(Web::default().fetch(&request).expect("answered"));
    let seen = served.join().expect("served");
    assert!(seen.starts_with("DELETE /permissions/P ") && seen.contains("Bearer t"), "{seen}");
}

#[test]
fn a_connection_gone_silent_fails_and_keeps_what_came() {
    let (address, served) = serve(|mut stream| {
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhalf").expect("half");
        stream
    });
    let web = Web::giving_up_after(Duration::from_millis(200));
    let mut kept = Vec::new();
    let failed = web.stream(&Request::get(address), &mut kept);
    assert!(matches!(failed, Err(Failure::Network(_))), "{failed:?}");
    assert_eq!(kept, b"half");
    drop(served.join().expect("served"));
}

#[test]
fn failures_read_as_sentences() {
    assert_eq!(
        Failure::Status(403, "denied\nmore".into()).to_string(),
        "the server answered 403: denied"
    );
    assert!(Failure::from(io::Error::other("disk")).to_string().contains("disk"));
    assert_eq!(Failure::Cancelled.to_string(), "cancelled");
    assert!(Failure::Late.to_string().ends_with("in time"));
    assert!(Failure::Network("dns".into()).to_string().contains("dns"));
    assert!(Failure::Format("json".into()).to_string().contains("json"));
    assert!(USER_AGENT.starts_with("OriginalSin/"));
    drop(Web::default());
}
