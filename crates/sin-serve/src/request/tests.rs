use super::*;

fn read(text: &str) -> io::Result<Option<Request>> {
    Request::read(&mut text.as_bytes())
}

fn with(headers: &str) -> Request {
    read(&format!("GET / HTTP/1.1\r\n{headers}\r\n\r\n")).expect("read").expect("a request")
}

#[test]
fn a_request_is_read_and_what_follows_is_left() {
    let text = "GET /api/photos?q=ada+in%20rome&from=30 HTTP/1.1\r\nHost: a\r\n\r\nGET /next";
    let mut from = text.as_bytes();
    let request = Request::read(&mut from).expect("read").expect("a request");
    assert_eq!((request.method.as_str(), request.path.as_str()), ("GET", "/api/photos"));
    assert_eq!(request.asked("q"), Some("ada in rome"));
    assert_eq!((request.asked("from"), request.asked("to")), (Some("30"), None));
    assert_eq!(request.header("host"), Some("a"));
    assert_eq!(from, b"GET /next");
    assert_eq!(read("").expect("hung up"), None);
}

#[test]
fn what_is_not_a_request_is_refused() {
    let long = format!("GET / HTTP/1.1\r\nx: {}\r\n\r\n", "x".repeat(20_000));
    let twice = "GET / HTTP/1.1\r\ncontent-length: 1\r\nContent-Length: 2\r\n\r\n";
    let cut = "GET / HTTP/1.1\r\nhost: a\r\n";
    for text in ["hello\r\n\r\n", "GET /\r\n\r\n", "GET / HTTP/1.1\r\nno colon\r\n\r\n", cut] {
        assert!(read(text).is_err(), "{text}");
    }
    assert!(read(&long).is_err() && read(twice).is_err() && read("GET / HT").is_err());
    assert!(Request::read(&mut &b"GET /\xff HTTP/1.1\r\n\r\n"[..]).is_err());
}

#[test]
fn the_pass_is_found_among_the_cookies() {
    assert_eq!(with("cookie: other=1; pass=abc").pass(), Some("abc"));
    assert_eq!((with("cookie: other=1").pass(), with("host: a").pass()), (None, None));
    assert!(keeping("abc").starts_with("pass=abc;"));
}

#[test]
fn the_length_is_known_or_the_request_is_not_understood() {
    assert_eq!(with("content-length: 12").length(), Some(12));
    assert_eq!(with("host: a").length(), Some(0));
    assert_eq!(with("content-length: -1").length(), None);
    assert_eq!(with("transfer-encoding: chunked").length(), None);
    assert!(with("host: a").stays() && !with("connection: Close").stays());
}

#[test]
fn a_part_of_a_file_is_asked_for_in_three_ways() {
    let span = |said: &str| with(&format!("range: bytes={said}")).span(100);
    assert_eq!((span("0-9"), span("90-200")), (Span::Part(0, 10), Span::Part(90, 10)));
    assert_eq!((span("40-"), span("-30")), (Span::Part(40, 60), Span::Part(70, 30)));
    assert_eq!((span("-500"), span("99-99")), (Span::Part(0, 100), Span::Part(99, 1)));
    assert_eq!((span("100-"), span("9-3")), (Span::Outside, Span::Outside));
    for odd in ["", "-", "-0", "a-b", "1-2,5-6"] {
        assert_eq!(span(odd), Span::All, "{odd}");
    }
    assert_eq!(with("host: a").span(100), Span::All);
    assert_eq!(with("range: bytes=0-").span(0), Span::Outside, "nothing to give");
}
