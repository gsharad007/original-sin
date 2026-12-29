use super::*;
use crate::http::Body;
use crate::testing::{Script, session};

#[test]
fn a_folder_is_shared_to_look_at_or_to_add_to() {
    let web = Script::new(&[("/permissions", r#"{"id":"P"}"#)]);
    let mut drive = Drive::new(&web, session());
    assert_eq!(drive.share_with("F1", "ann@example.com", false).expect("shared"), "P");
    drive.share_with("F1", "bob@example.com", true).expect("shared");
    let sent = web.sent();
    assert!(sent[0].url.starts_with(&format!("{FILES}/F1/permissions?")));
    assert!(sent[0].url.contains("&sendNotificationEmail=true"));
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

#[test]
fn everyone_but_the_owner_is_listed_page_by_page() {
    let first = r#"{"nextPageToken":"n","permissions":[
        {"id":"O","role":"owner","emailAddress":"me@example.com"},
        {"id":"A","role":"reader","emailAddress":"Ann@Example.com"}]}"#;
    let last = r#"{"permissions":[{"id":"B","role":"writer","emailAddress":"bob@example.com"}]}"#;
    let web = Script::new(&[("pageToken=n", last), ("/permissions", first)]);
    let found = Drive::new(&web, session()).shared_with("F1").expect("listed");
    let person = |id: &str, address: &str, can_add| Permission {
        id: id.into(),
        address: address.into(),
        can_add,
    };
    assert_eq!(
        found,
        [person("A", "ann@example.com", false), person("B", "bob@example.com", true)]
    );
}

#[test]
fn someone_is_taken_off_or_only_let_look() {
    let web = Script::new(&[("permissions/GONE", "!404"), ("permissions/P", r#"{"id":"P"}"#)]);
    let mut drive = Drive::new(&web, session());
    drive.let_add("F1", "P", false).expect("changed");
    drive.unshare("F1", "P").expect("taken off");
    // WHY: Drive answers so too for a folder of another account, still shared
    assert!(drive.unshare("F1", "GONE").is_err());
    let sent = web.sent();
    assert_eq!(sent[0].body, Body::Patch(r#"{"role":"reader"}"#.into()));
    assert_eq!(sent[1].body, Body::Delete);
    assert_eq!(sent[1].url, format!("{FILES}/F1/permissions/P?supportsAllDrives=true"));
}
