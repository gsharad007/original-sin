use sin_library::export::Format;

use super::*;
use crate::app::library::Field;
use crate::app::library::testing::library;
use crate::app::library::tools::{self, Tool};

fn uploaded(sent: usize, failed: &[&str], stopped: bool) -> Uploaded {
    Uploaded {
        link: "https://drive.google.com/drive/folders/F".into(),
        title: "Trip".into(),
        sent,
        failed: failed.iter().map(|&f| f.to_owned()).collect(),
        stopped,
    }
}

#[test]
fn an_upload_takes_the_photos_shown_made_as_the_export_settings_say() {
    let mut library = library(&["a.jpg", "clip.mp4", "b.jpg"]);
    library.format = Format::Png;
    *library.draft_mut(Field::ShareTitle) = "Trip".into();
    let started = library.tool(tools::Msg::Run(Tool::Upload));
    let [Cmd::Upload(uploading)] = started.as_slice() else { panic!("{started:?}") };
    let names: Vec<_> = uploading.items.iter().map(|i| i.file_name.as_str()).collect();
    assert_eq!(names, ["b.png", "a.png"], "videos are left out of copies");
    assert_eq!((uploading.options.format, uploading.title.as_str()), (Format::Png, "Trip"));
    assert_eq!(uploading.signing, Signing::default());
    assert!(library.tasks.is_running(Kind::Upload));
    assert_eq!(library.tool(tools::Msg::Run(Tool::Upload)), []);
}

#[test]
fn videos_alone_are_not_uploaded_as_copies() {
    let mut library = library(&["clip.mp4"]);
    assert_eq!(library.start_upload("/lib".into()), []);
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("no photos")));
}

#[test]
fn a_finished_upload_opens_its_folder_and_says_what_was_left_out() {
    let mut library = library(&["a.jpg"]);
    drop(library.start_upload("/lib".into()));
    let opened = library.upload(Msg::Uploaded(Ok(uploaded(2, &[], false))));
    assert_eq!(opened, [Cmd::OpenPath("https://drive.google.com/drive/folders/F".into())]);
    assert!(!library.tasks.is_running(Kind::Upload));
    assert_eq!(
        library.notice.as_deref(),
        Some("Uploaded 2 files to the Google Drive folder \u{201c}Trip\u{201d}.")
    );
    let one = told(&uploaded(1, &["a.jpg: busy"], false));
    assert_eq!(
        one,
        "Uploaded 1 file to the Google Drive folder \u{201c}Trip\u{201d}. One could not be sent: a.jpg: busy"
    );
    let two = told(&uploaded(0, &["a", "b"], false));
    assert!(two.ends_with("2 could not be sent, the first: a"));
}

#[test]
fn a_stopped_or_failed_upload_opens_nothing() {
    let mut library = library(&["a.jpg"]);
    assert_eq!(library.upload(Msg::Uploaded(Ok(uploaded(1, &[], true)))), []);
    let stopped = "Upload stopped. 1 file reached the Google Drive folder \u{201c}Trip\u{201d} before it did.";
    assert_eq!(library.notice.as_deref(), Some(stopped));
    assert_eq!(library.upload(Msg::Uploaded(Err("offline".into()))), []);
    assert_eq!(library.notice.as_deref(), Some("Could not upload to Google Drive: offline"));
}

#[test]
fn signings_match_by_client_and_whether_signed_in() {
    let tokens = sin_cloud::oauth::Tokens {
        access_token: "a".into(),
        refresh_token: None,
        expires_in: None,
    };
    let signed =
        Signing { session: Some(Session::new(Client::default(), tokens)), ..Signing::default() };
    assert_ne!(signed, Signing::default());
    assert_eq!(signed.clone(), signed);
}
