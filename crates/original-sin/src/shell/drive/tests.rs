use sin_cloud::http::Failure;

use super::*;
use crate::shell::tests::{Canned, post, session, wait_for};

#[test]
fn listing_reports_the_photos_found() {
    let listing = br#"{"files":[{"id":"1","name":"a.jpg","mimeType":"image/jpeg"}]}"#.to_vec();
    let (post, inbox) = post();
    run(
        Cmd::List { session: session(), folder: "root".into() },
        post,
        &mut Cancel::default(),
        Canned::new(Ok(listing)),
    );
    let listed = wait_for(&inbox, |msg| match msg {
        crate::app::Msg::Drive(Msg::Listed(result)) => Some(result),
        _ => None,
    });
    assert_eq!(listed.map(|(_, files)| files.len()), Ok(1));
}

fn remote() -> RemoteFile {
    RemoteFile {
        id: String::new(),
        relative: PathBuf::new(),
        size: None,
        md5: None,
        modified: None,
    }
}

#[test]
fn downloading_fills_a_staging_folder() {
    let into = tempfile::tempdir().expect("temp");
    let files = vec![RemoteFile { id: "1".into(), relative: "a.jpg".into(), ..remote() }];
    let (post, inbox) = post();
    let stop = AtomicBool::new(false);
    let job = Download {
        session: session(),
        files: &files,
        into: into.path().join("stage"),
        stop: &stop,
    };
    let (_, outcomes, folder) =
        download(Canned::new(Ok(b"hello".to_vec())).as_ref(), job, &post).expect("downloaded");
    assert!(matches!(&outcomes[..], [Fetched::Saved(_)]));
    assert_eq!(std::fs::read(folder.join("a.jpg")).expect("read"), b"hello");
    let progress = wait_for(&inbox, |msg| match msg {
        crate::app::Msg::Drive(Msg::Fetched(done, _)) => Some(done),
        _ => None,
    });
    assert_eq!(progress, 1);
}

#[test]
fn a_failing_network_is_reported_and_staging_is_per_folder() {
    let failing = Canned::new(Err(Failure::Network("offline".into())));
    assert!(list(failing.as_ref(), session(), "root", &AtomicBool::new(false)).is_err());
    assert!(staging("abc/def", "Ann").ends_with("drive/abc_def"));
    assert_ne!(staging("root", "Ann (ann@example.com)"), staging("root", "Ann (a@example.com)"));
    let (post, inbox) = post();
    run(
        Cmd::Download {
            session: session(),
            files: vec![],
            folder: "x".into(),
            account: "Ann".into(),
        },
        post,
        &mut Cancel::default(),
        failing,
    );
    let downloaded = wait_for(&inbox, |msg| match msg {
        crate::app::Msg::Drive(Msg::Downloaded(result)) => Some(result),
        _ => None,
    });
    assert!(downloaded.is_ok_and(|(_, outcomes, _)| outcomes.is_empty()));
}

#[test]
fn new_work_does_not_wake_what_was_stopped() {
    let mut stop = Cancel::default();
    let listing = || Cmd::List { session: session(), folder: "root".into() };
    let (post, _inbox) = post();
    run(listing(), post.clone(), &mut stop, Canned::new(Ok(b"{}".to_vec())));
    let first = stop.clone();
    run(Cmd::Cancel, post.clone(), &mut stop, Canned::new(Ok(Vec::new())));
    run(listing(), post, &mut stop, Canned::new(Ok(b"{}".to_vec())));
    assert!(first.is_requested() && !stop.is_requested());
}
