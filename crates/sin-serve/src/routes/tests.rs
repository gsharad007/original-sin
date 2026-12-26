use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tempfile::TempDir;

use super::*;
use crate::tests::{code, on_disk};

/// A house with a photo in it, and how many have arrived.
struct Home {
    _folders: [TempDir; 2],
    house: House,
    arrived: Arc<AtomicUsize>,
}

fn home() -> Home {
    let (folder, library) = on_disk();
    let inbox = tempfile::tempdir().expect("temp");
    let arrived = Arc::<AtomicUsize>::default();
    let counted = Arc::clone(&arrived);
    let tell = move |told| {
        if told == crate::Told::Arrived {
            counted.fetch_add(1, Ordering::Relaxed);
        }
    };
    let house = House::new(code(), inbox.path().join("new"), Arc::new(tell));
    house.show(Some(library));
    Home { _folders: [folder, inbox], house, arrived }
}

impl Home {
    /// What this request, sent with this body, is answered.
    fn told(&self, first: &str, headers: &str, body: &str) -> String {
        let length = body.len();
        let text = format!("{first} HTTP/1.1\r\n{headers}content-length: {length}\r\n\r\n");
        let request = Request::read(&mut text.as_bytes()).expect("read").expect("a request");
        answer(&self.house, &request, &mut body.as_bytes()).sent()
    }

    /// As a device that has been let in.
    fn inside(&self, first: &str, body: &str) -> String {
        let Knock::Open(pass) = self.house.door.knock("abcdefgh") else { panic!("let in") };
        self.told(first, &format!("host: 127.0.0.1\r\ncookie: pass={pass}\r\n"), body)
    }

    fn outside(&self, first: &str) -> String {
        self.told(first, "host: 192.168.1.7:8420\r\n", "")
    }
}

fn status(reply: &str) -> &str {
    reply.split(' ').nth(1).unwrap_or_default()
}

#[test]
fn nothing_is_told_to_a_device_that_has_not_given_the_code() {
    let home = home();
    let door = home.outside("GET /");
    assert!(status(&door) == "200" && door.contains("name=\"code\""));
    for asked in ["/api/photos", "/api/lists", "/small/0101010101010101", "/file/0101010101010101"]
    {
        let told = home.outside(&format!("GET {asked}"));
        assert!(status(&told) == "401" && !told.contains("ada"), "{told}");
    }
    let sent = home.told("POST /api/send?name=a.jpg", "host: 127.0.0.1\r\n", "one");
    assert!(status(&sent) == "401" && home.arrived.load(Ordering::Relaxed) == 0);
    assert_eq!(status(&home.outside("GET /home.js")), "200", "the page's parts tell nothing");
}

#[test]
fn the_code_lets_a_device_in_and_too_many_wrong_ones_no_one() {
    let home = home();
    let entered = home.outside("GET /?code=ABCD+efgh");
    assert!(status(&entered) == "303" && entered.contains("Set-Cookie: pass="));
    let wrong = home.outside("GET /?code=wrongone");
    assert!(status(&wrong) == "403" && wrong.contains("name=\"code\""), "asked again");
    let last = (0..20).map(|_| home.outside("GET /?code=wrongone")).last().expect("told");
    assert_eq!(status(&last), "429");
    assert_eq!(status(&home.outside("GET /?code=abcdefgh")), "429", "not even the right one");
}

#[test]
fn a_page_elsewhere_that_points_here_is_told_nothing() {
    let home = home();
    for headers in ["host: evil.example\r\n", ""] {
        assert_eq!(status(&home.told("GET /", headers, "")), "421");
    }
}

#[test]
fn photos_are_looked_through() {
    let home = home();
    assert!(home.inside("GET /", "").contains("home.js"));
    assert!(home.inside("GET /api/photos?q=ada", "").contains("\"total\":1"));
    assert!(home.inside("GET /api/photos?from=1", "").contains("0101010101010101"));
    assert!(home.inside("GET /api/lists", "").contains("Rome"));
    for picture in ["small", "large", "file"] {
        let told = home.inside(&format!("GET /{picture}/0101010101010101"), "");
        assert!(status(&told) == "200" && told.contains("image/jpeg"), "{picture}");
    }
    for nothing in ["/other/0101010101010101", "/small/9999999999999999", "/small", "/../etc"] {
        assert_eq!(status(&home.inside(&format!("GET {nothing}"), "")), "404", "{nothing}");
    }
    assert_eq!(status(&home.inside("DELETE /small/0101010101010101", "")), "405");
}

#[test]
fn photos_are_sent_to_wait() {
    let home = home();
    let send = |name: &str, body: &str| home.inside(&format!("POST /api/send?name={name}"), body);
    assert!(send("a.jpg", "one").ends_with("\"waiting\""));
    assert!(send("b.jpg", "one").ends_with("\"known\""));
    assert_eq!(status(&send("a.exe", "one")), "415");
    assert_eq!(home.arrived.load(Ordering::Relaxed), 1);
}

#[test]
fn whoever_sends_a_photo_is_told_why_it_was_not_kept() {
    let said = |kind: io::ErrorKind| told(&Err(Refused::Failed(kind.into()))).sent();
    assert!(said(io::ErrorKind::StorageFull).contains("disk is full"));
    assert!(said(io::ErrorKind::UnexpectedEof).contains("did not all arrive"));
    assert!(said(io::ErrorKind::PermissionDenied).starts_with("HTTP/1.1 500"));
}
