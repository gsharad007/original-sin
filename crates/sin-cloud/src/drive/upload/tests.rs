use std::io::Write;
use std::sync::{Arc, Mutex};

use super::*;
use crate::http::{Body, Transport};
use crate::oauth::{Client, Session, Tokens};
use sin_cast::SaturatingFrom;

const HELLO_MD5: &str = "5d41402abc4b2a76b9719d911017c592";

/// Answers requests in turn, and keeps them.
struct Replies {
    answers: Mutex<Vec<Result<String, Failure>>>,
    sent: Mutex<Vec<Request>>,
}

impl Replies {
    fn new(answers: Vec<Result<String, Failure>>) -> Self {
        Self { answers: Mutex::new(answers), sent: Mutex::new(Vec::new()) }
    }

    fn sent(&self) -> Vec<Request> {
        self.sent.lock().expect("sent").clone()
    }
}

impl Transport for Replies {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.sent.lock().expect("sent").push(request.clone());
        let next = {
            let mut answers = self.answers.lock().expect("answers");
            (!answers.is_empty()).then(|| answers.remove(0))
        };
        next.unwrap_or_else(|| Err(Failure::Network("no more answers".into())))
            .map(String::into_bytes)
    }

    fn stream(&self, request: &Request, sink: &mut dyn Write) -> Result<u64, Failure> {
        let body = self.fetch(request)?;
        sink.write_all(&body)?;
        Ok(u64::saturating_from(body.len()))
    }
}

fn session() -> Session {
    let tokens = Tokens {
        access_token: "t".into(),
        refresh_token: Some("r".into()),
        expires_in: Some(3600),
    };
    Session::new(Client::default(), tokens)
}

fn hello() -> Upload {
    Upload { name: "a.JPG".into(), content: Content::Bytes(Arc::from(&b"hello"[..])) }
}

#[expect(clippy::unnecessary_wraps, reason = "it stands for an answer")]
fn made(md5: &str) -> Result<String, Failure> {
    Ok(format!(r#"{{"id":"A","md5Checksum":"{md5}"}}"#))
}

#[test]
fn a_folder_is_made_and_a_file_sent_into_it_and_checked() {
    let web = Replies::new(vec![Ok(r#"{"id":"F1"}"#.into()), made(&HELLO_MD5.to_uppercase())]);
    let mut drive = Drive::new(&web, session());
    assert_eq!(drive.make_folder("Trip").expect("a folder"), "F1");
    drive.upload("F1", &hello(), &|_| {}).expect("sent");
    let sent = web.sent();
    let folder = r#"{"mimeType":"application/vnd.google-apps.folder","name":"Trip"}"#;
    assert_eq!((&sent[0].body, sent[0].bearer.as_deref()), (&Body::Json(folder.into()), Some("t")));
    let Body::Related { metadata, mime, content } = &sent[1].body else { panic!("{:?}", sent[1]) };
    assert_eq!(metadata, r#"{"name":"a.JPG","parents":["F1"]}"#);
    assert_eq!((mime.as_str(), content), ("image/jpeg", &hello().content));
    assert!(sent[1].url.contains("uploadType=multipart"));
    assert_eq!(folder_link("F1"), "https://drive.google.com/drive/folders/F1");
}

#[test]
fn a_dropped_connection_or_a_busy_server_is_tried_again_then_given_up() {
    let answers = vec![
        Err(Failure::Network("reset".into())),
        Err(Failure::Status(503, "busy".into())),
        made(HELLO_MD5),
    ];
    let web = Replies::new(answers);
    let paused = Mutex::new(Vec::new());
    let pause = |tries| paused.lock().expect("paused").push(tries);
    Drive::new(&web, session()).upload("F", &hello(), &pause).expect("the third try");
    assert_eq!(*paused.lock().expect("paused"), [1, 2]);
    let web = Replies::new(vec![Err(Failure::Network("down".into())); 4]);
    let failed = Drive::new(&web, session()).upload("F", &hello(), &|_| {});
    assert_eq!((failed, web.sent().len()), (Err(Failure::Network("down".into())), 3));
}

#[test]
fn a_copy_that_differs_or_a_sign_in_that_may_not_add_files_is_told() {
    let answers = vec![made("0000"), Ok(r#"{"id":"A"}"#.into())];
    let web = Replies::new(answers);
    let mut drive = Drive::new(&web, session());
    for _ in 0..2 {
        let differs = drive.upload("F", &hello(), &|_| {}).map_err(|e| e.to_string());
        assert!(differs.is_err_and(|why| why.contains("not the same")));
    }
    let scope = Failure::Status(
        403,
        r#"{"error":{"message":"Request had insufficient authentication scopes."}}"#.into(),
    );
    let web = Replies::new(vec![Err(scope), Err(Failure::Status(403, "rate".into()))]);
    let mut drive = Drive::new(&web, session());
    let refused = drive.make_folder("Trip").map_err(|e| e.to_string());
    assert!(refused.is_err_and(|why| why.contains("sign in again")));
    assert_eq!(drive.make_folder("Trip"), Err(Failure::Status(403, "rate".into())));
    assert_eq!(web.sent().len(), 2, "a refusal is not tried again");
}

#[test]
fn files_are_read_from_disk_and_named_by_type() {
    let folder = tempfile::tempdir().expect("temp");
    let path = folder.path().join("a.jpg");
    std::fs::write(&path, b"hello").expect("write");
    assert_eq!(md5_of(&Content::File(path)).as_deref(), Ok(HELLO_MD5));
    assert!(md5_of(&Content::File(folder.path().join("gone"))).is_err());
    let types = ["a.HEIC", "b.dng", "c.mov", "d.tif", "e.webp", "f.avif", "g.png", "h", "i.mp4"];
    let named = types.map(mime_of).join(" ");
    let wanted = "image/heif image/x-adobe-dng video/quicktime image/tiff image/webp image/avif \
                    image/png application/octet-stream video/mp4";
    assert_eq!(named, wanted);
}
