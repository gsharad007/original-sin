use sin_cloud::http::Failure;
use sin_cloud::oauth::Tokens;

use super::*;
use crate::shell::tests::{Canned, post, wait_for};

fn session() -> Session {
    let tokens = Tokens { access_token: "a".into(), refresh_token: None, expires_in: Some(3600) };
    Session::new(Client::default(), tokens)
}

#[test]
fn listing_reports_the_photos_found() {
    let listing = br#"{"files":[{"id":"1","name":"a.jpg","mimeType":"image/jpeg"}]}"#.to_vec();
    let (post, inbox) = post();
    let stop = Arc::new(AtomicBool::new(false));
    run(
        Cmd::List { session: session(), folder: "root".into() },
        post,
        &stop,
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
    assert!(staging("abc/def").ends_with("drive/abc_def"));
    let (post, inbox) = post();
    let stop = Arc::new(AtomicBool::new(false));
    run(
        Cmd::Download { session: session(), files: vec![], folder: "x".into() },
        post,
        &stop,
        failing,
    );
    let downloaded = wait_for(&inbox, |msg| match msg {
        crate::app::Msg::Drive(Msg::Downloaded(result)) => Some(result),
        _ => None,
    });
    assert!(downloaded.is_ok_and(|(_, outcomes, _)| outcomes.is_empty()));
}
