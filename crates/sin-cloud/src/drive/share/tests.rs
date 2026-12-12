use super::*;
use crate::http::Body;
use crate::oauth::{Client, Session, Tokens};
use crate::testing::Script;

fn session() -> Session {
    let tokens = Tokens {
        access_token: "t".into(),
        refresh_token: Some("r".into()),
        expires_in: Some(3600),
    };
    Session::new(Client::default(), tokens)
}

#[test]
fn a_folder_is_shared_to_look_at_or_to_add_to() {
    let web = Script::new(&[("/permissions", r#"{"id":"P"}"#)]);
    let mut drive = Drive::new(&web, session());
    drive.share_with("F1", "ann@example.com", false).expect("shared");
    drive.share_with("F1", "bob@example.com", true).expect("shared");
    let sent = web.sent();
    assert!(sent[0].url.starts_with(&format!("{FILES}/F1/permissions?sendNotificationEmail=true")));
    let reader = r#"{"emailAddress":"ann@example.com","role":"reader","type":"user"}"#;
    let writer = r#"{"emailAddress":"bob@example.com","role":"writer","type":"user"}"#;
    assert_eq!(
        [&sent[0].body, &sent[1].body],
        [&Body::Json(reader.into()), &Body::Json(writer.into())]
    );
    assert_eq!(sent[0].bearer.as_deref(), Some("t"));
}

#[test]
fn copies_go_in_the_bin_and_one_already_gone_is_no_matter() {
    let web = Script::new(&[("files/A1", r#"{"id":"A1"}"#), ("files/GONE", "!404")]);
    let mut drive = Drive::new(&web, session());
    drive.bin("A1").expect("binned");
    drive.bin("GONE").expect("already gone");
    let sent = web.sent();
    assert_eq!(sent[0].url, format!("{FILES}/A1?supportsAllDrives=true&fields=id"));
    assert_eq!(sent[0].body, Body::Patch(r#"{"trashed":true}"#.into()));
}

#[test]
fn a_sign_in_that_may_not_change_drive_is_told_so() {
    let refused = "!403";
    let web = Script::new(&[("/permissions", refused)]);
    let failed = Drive::new(&web, session()).share_with("F", "a@b.c", false);
    assert!(matches!(failed, Err(Failure::Status(403, _))), "{failed:?}");
}
