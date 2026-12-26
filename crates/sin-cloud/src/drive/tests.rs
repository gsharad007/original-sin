use super::*;
use crate::testing::{Script, session};

const HELLO_MD5: &str = "5d41402abc4b2a76b9719d911017c592";

fn remote(id: &str, relative: &str, md5: Option<&str>) -> RemoteFile {
    RemoteFile {
        id: id.into(),
        relative: relative.into(),
        size: Some(5),
        md5: md5.map(str::to_owned),
        modified: None,
    }
}

/// What downloading the files into the folder gives, unwatched, stopped
/// before it starts or not.
fn fetched(
    script: &Script,
    files: &[RemoteFile],
    (folder, stopped): (&Path, bool),
) -> Vec<Fetched> {
    Drive::new(script, session()).download(files, folder, &AtomicBool::new(stopped), &|_, _| ())
}

#[test]
fn folder_links_give_their_ids() {
    let id = "1AbCdEfGhIjKlMnOp_-q";
    assert_eq!(
        folder_id(&format!("https://drive.google.com/drive/folders/{id}?usp=sharing")),
        Some(id.into())
    );
    assert_eq!(
        folder_id(&format!("https://drive.google.com/drive/u/0/folders/{id}")),
        Some(id.into())
    );
    assert_eq!(folder_id(&format!("https://drive.google.com/open?id={id}&x=1")), Some(id.into()));
    assert_eq!(folder_id(id), Some(id.into()));
    assert_eq!(folder_id("  "), Some("root".into()));
    assert_eq!(folder_id("My Drive"), Some("root".into()));
    assert_eq!(folder_id("https://example.com/nothing"), None);
}

#[test]
fn only_photos_and_videos_count() {
    assert!(is_media("image/jpeg", "a.jpg"));
    assert!(is_media("video/mp4", "clip"));
    assert!(is_media("application/octet-stream", "raw.CR2"));
    assert!(!is_media("application/pdf", "doc.pdf"));
    assert!(!is_media("application/vnd.google-apps.document", "notes.jpg"));
}

#[test]
fn names_are_made_safe() {
    assert_eq!(safe_name("a/b:c*?.jpg"), "a_b_c__.jpg");
    assert_eq!(safe_name("trailing. "), "trailing");
    assert_eq!(safe_name(".."), "_");
    assert_eq!(safe_name("  "), "_");
}

#[test]
fn listing_walks_folders_and_pages() {
    let script = Script::new(&[
        ("pageToken=p2", r#"{"files":[{"id":"v","name":"clip.mp4","mimeType":"video/mp4"}]}"#),
        (
            "%27sub%27",
            r#"{"files":[{"id":"x","name":"deep.jpg","mimeType":"image/jpeg","size":"5","md5Checksum":"ABC","modifiedTime":"2020-01-02T03:04:05.000Z"}]}"#,
        ),
        (
            "%27root%27",
            r#"{"nextPageToken":"p2","files":[{"id":"sub","name":"Trip","mimeType":"application/vnd.google-apps.folder"},{"id":"d","name":"doc.pdf","mimeType":"application/pdf"},{"id":"root","name":"loop","mimeType":"application/vnd.google-apps.folder"}]}"#,
        ),
    ]);
    let mut drive = Drive::new(&script, session());
    let found = drive.list_media("root", &AtomicBool::new(false)).expect("list");
    let paths: Vec<_> = found.iter().map(|f| f.relative.clone()).collect();
    assert_eq!(paths, [PathBuf::from("Trip/deep.jpg"), PathBuf::from("clip.mp4")]);
    assert_eq!(found[0].md5.as_deref(), Some("abc"));
    assert!(found[0].modified.is_some());
    assert!(script.sent().iter().all(|r| r.bearer.as_deref() == Some("t")));
}

#[test]
fn listing_can_be_stopped() {
    let script = Script::new(&[]);
    let mut drive = Drive::new(&script, session());
    assert_eq!(drive.list_media("root", &AtomicBool::new(true)), Err(Failure::Cancelled));
}

#[test]
fn who_names_the_account() {
    let script = Script::new(&[(
        "/about",
        r#"{"user":{"displayName":"Ann","emailAddress":"ann@example.com"}}"#,
    )]);
    assert_eq!(Drive::new(&script, session()).who(), Ok("Ann (ann@example.com)".to_owned()));
    let broken = Script::new(&[("/about", "nope")]);
    assert!(matches!(Drive::new(&broken, session()).who(), Err(Failure::Format(_))));
}

#[test]
fn downloads_never_overwrite_and_keep_drive_dates() {
    let folder = tempfile::tempdir().expect("temp");
    fs::create_dir_all(folder.path().join("Trip")).expect("mkdir");
    fs::write(folder.path().join("Trip/a.jpg"), b"other").expect("seed");
    let script = Script::new(&[("files/good", "hello")]);
    let mut file = remote("good", "Trip/a.jpg", Some(HELLO_MD5));
    file.modified = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_hours(300_000));
    let heard = std::sync::Mutex::new(0);
    let report = |done: usize, _: &Fetched| *heard.lock().expect("lock") = done;
    let stop = AtomicBool::new(false);
    let files = [file];
    let outcomes = Drive::new(&script, session()).download(&files, folder.path(), &stop, &report);
    let saved = folder.path().join("Trip/a (2).jpg");
    assert_eq!(outcomes, [Fetched::Saved(saved.clone())]);
    assert_eq!(fs::read(folder.path().join("Trip/a.jpg")).expect("read"), b"other");
    assert_eq!(*heard.lock().expect("lock"), 1);
    assert_eq!(fs::metadata(saved).and_then(|m| m.modified()).ok(), files[0].modified);
}

#[test]
fn corrupt_downloads_leave_nothing_behind() {
    let folder = tempfile::tempdir().expect("temp");
    let script = Script::new(&[("files/bad", "hellx")]);
    let files = [remote("bad", "b.jpg", Some(HELLO_MD5))];
    let outcomes = fetched(&script, &files, (folder.path(), false));
    assert!(matches!(&outcomes[0], Fetched::Failed(_, why) if why.contains("checksum")));
    assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 0);
}

#[test]
fn files_already_here_are_skipped() {
    let folder = tempfile::tempdir().expect("temp");
    fs::write(folder.path().join("a.jpg"), b"hello").expect("seed");
    fs::write(folder.path().join("n.jpg"), b"hello").expect("seed");
    let script = Script::new(&[]);
    let files = [remote("a", "a.jpg", Some(HELLO_MD5)), remote("n", "n.jpg", None)];
    let outcomes = fetched(&script, &files, (folder.path(), false));
    assert!(outcomes.iter().all(|o| matches!(o, Fetched::AlreadyHere(_))));
    assert_eq!(script.sent(), Vec::<Request>::new());
}

#[test]
fn short_downloads_and_stops_are_reported() {
    let folder = tempfile::tempdir().expect("temp");
    let script = Script::new(&[("files/s", "hel"), ("files/gone", "!404")]);
    let files = [remote("s", "s.jpg", None), remote("gone", "g.jpg", None)];
    let outcomes = fetched(&script, &files, (folder.path(), false));
    assert!(matches!(&outcomes[0], Fetched::Failed(_, why) if why.contains("3 bytes")));
    assert!(matches!(&outcomes[1], Fetched::Failed(_, why) if why.contains("404")));
    let stopped = fetched(&script, &files, (folder.path(), true));
    assert_eq!(stopped, Vec::<Fetched>::new());
}

/// A network whose user presses Stop while the first file is on its way.
struct StoppedHalfway<'a>(&'a AtomicBool);

impl Transport for StoppedHalfway<'_> {
    fn fetch(&self, _: &Request) -> Result<Vec<u8>, Failure> {
        Err(Failure::Network("only files are asked for".into()))
    }

    fn stream(&self, _: &Request, sink: &mut dyn Write) -> Result<u64, Failure> {
        sink.write_all(b"he")?;
        self.0.store(true, Ordering::Relaxed);
        sink.write_all(b"llo")?;
        Ok(5)
    }
}

#[test]
fn stopping_gives_up_the_file_on_its_way() {
    let folder = tempfile::tempdir().expect("temp");
    let stop = AtomicBool::new(false);
    let files = [remote("a", "a.jpg", None), remote("b", "b.jpg", None)];
    let web = StoppedHalfway(&stop);
    let outcomes =
        Drive::new(&web, session()).download(&files, folder.path(), &stop, &|_, _| panic!("told"));
    assert_eq!(outcomes, Vec::<Fetched>::new());
    assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 0, "no half file is left");
}

#[test]
fn an_expired_token_is_renewed_once() {
    let script = Script::new(&[
        ("oauth2", r#"{"access_token":"new","expires_in":3600}"#),
        ("/about", "!401"),
    ]);
    let mut drive = Drive::new(&script, session());
    assert!(matches!(drive.who(), Err(Failure::Status(401, _))));
    let bearers: Vec<_> = script.sent().iter().filter_map(|r| r.bearer.clone()).collect();
    assert_eq!(bearers, ["t", "new"]);
    assert_eq!(drive.into_session().refresh_token(), Some("r"));
}
