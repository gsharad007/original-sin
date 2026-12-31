//! Shared albums brought up to date against a Drive that answers from a
//! script.

use std::collections::BTreeSet;
use std::path::Path;

use sin_catalog::shares::{Grant, Sent, Share};
use sin_output::export::{ExportItem, ExportOptions, Format};

use super::*;
use crate::app::library::family::{Msg as Family, Outgoing, Photo, Update, Updating};

/// A network that answers each request with the first answer whose
/// needle is in its address, and keeps the addresses asked.
struct Script(Vec<(&'static str, Vec<u8>)>, Mutex<Vec<String>>);

impl Transport for Script {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.1.lock().expect("lock").push(request.url.clone());
        let answer = self.0.iter().find(|(needle, _)| request.url.contains(needle));
        match answer.map(|(_, body)| body.as_slice()) {
            Some(b"!refused") => Err(Failure::Status(403, "refused".into())),
            Some(body) => Ok(body.to_vec()),
            None => Err(Failure::Status(404, request.url.clone())),
        }
    }
}

/// Drive's side: the folder holds an old copy of b.jpg, which has left
/// the album, and a photo the family added.
fn drive() -> Arc<Script> {
    let listing = r#"{"files":[
        {"id":"OLD","name":"b.jpg","mimeType":"image/jpeg","size":"5"},
        {"id":"THEIRS","name":"beach.jpg","mimeType":"image/jpeg","size":"6"}]}"#;
    let answers: Vec<(&'static str, &[u8])> = vec![
        ("upload/drive", br#"{"id":"NEW","md5Checksum":"5ae0c1c8a5260bc7b6648f6fbd115c35"}"#),
        ("/permissions", br#"{"id":"P"}"#),
        ("files?fields=id", br#"{"id":"F1"}"#),
        ("files?q=", listing.as_bytes()),
        ("files/OLD?", br#"{"id":"OLD"}"#),
        ("files/THEIRS?alt=media", b"family"),
    ];
    let answers = answers.into_iter().map(|(needle, body)| (needle, body.to_vec())).collect();
    Arc::new(Script(answers, Mutex::new(Vec::new())))
}

/// a.jpg, sent whole.
fn a_photo() -> Photo {
    let item = ExportItem {
        relative: "a.jpg".into(),
        rotation: sin_catalog::Rotation::default(),
        develop: sin_catalog::Develop::default(),
        file_name: "a.jpg".into(),
        xmp: None,
    };
    Photo { key: "a.jpg".into(), item, look: "look a".into(), whole: true }
}

/// A Drive that lists the same folder but refuses to share it, to bin and
/// to hand over the family's photo.
fn refusing() -> Arc<Script> {
    let mut answers = Arc::try_unwrap(drive()).ok().expect("one owner").0;
    let refuse = ["/permissions", "files/OLD?", "files/THEIRS?alt=media"];
    answers.retain(|(needle, _)| !refuse.contains(needle));
    answers.splice(0..0, refuse.map(|needle| (needle, b"!refused".to_vec())));
    Arc::new(Script(answers, Mutex::new(Vec::new())))
}

/// The album "Trip" holding only a.jpg, shared with Ann already and now
/// with Bob too, its b.jpg copy once sent.
/// A library of one photo, `a.jpg`, and the window over it, reaching
/// the network through `web`.
fn shell_over(web: Arc<dyn Transport>) -> (tempfile::TempDir, Shell) {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join("a.jpg"), b"photo").expect("a photo");
    let mut shell = shell();
    shell.web = web;
    (root, shell)
}

fn trip(root: &Path, folder: &str) -> Updating {
    let mut share =
        Share::new(["ann@example.com", "bob@example.com"].map(String::from).into(), true);
    share.folder = folder.to_owned();
    share.granted("ann@example.com", Grant { id: "A".into(), can_add: true });
    share.sent.insert("b.jpg".into(), Sent { id: "OLD".into(), look: "look b".into() });
    let photos = vec![a_photo()];
    let options = ExportOptions {
        folder: PathBuf::new(),
        longest_side: None,
        format: Format::Png,
        watermark: None,
        effort: sin_output::export::Effort::default(),
    };
    let albums = vec![Outgoing { name: "Trip".into(), share, photos, away: BTreeSet::new() }];
    Updating { root: root.to_path_buf(), albums, options, signing: signed_in() }
}

fn updated(shell: &mut Shell, job: Updating) -> (PathBuf, Result<Vec<Update>, String>) {
    shell.run(Cmd::Library(library::Cmd::Family(Box::new(job))), &egui::Context::default());
    wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(library::Msg::Family(Family::Updated(root, done))) => Some((root, done)),
        _ => None,
    })
}

#[test]
fn a_shared_album_is_sent_tidied_and_takes_in_what_family_added() {
    let web = drive();
    let (root, mut shell) = shell_over(web.clone());
    let (told_root, done) = updated(&mut shell, trip(root.path(), "F1"));
    assert_eq!(told_root, root.path());
    let [update] = &done.expect("updated")[..] else { panic!("one album") };
    let saved = Path::new("Shared albums").join("Trip").join("beach.jpg");
    assert_eq!((update.sent, update.removed, &update.received), (1, 1, &vec![saved.clone()]));
    assert_eq!((update.failed.len(), update.stopped), (0, false));
    let share = &update.share;
    assert_eq!(share.sent.keys().collect::<Vec<_>>(), ["a.jpg"]);
    assert_eq!(share.sent["a.jpg"], Sent { id: "NEW".into(), look: "look a".into() });
    assert_eq!(share.received["THEIRS"], "Shared albums/Trip/beach.jpg");
    assert!(share.untold().is_empty(), "Bob was told");
    assert_eq!(std::fs::read(root.path().join(&saved)).expect("saved"), b"family");
    let asked = web.1.lock().expect("lock").clone();
    assert_eq!(asked.iter().filter(|url| url.contains("/permissions")).count(), 1, "only Bob");
    assert!(shell.stops.contains_key(&Kind::Family), "it can be stopped");
}

#[test]
fn a_new_share_gets_a_folder_and_a_failure_is_told_not_lost() {
    let root = tempfile::tempdir().expect("temp");
    let mut shell = shell();
    shell.web = drive();
    let (_, done) = updated(&mut shell, trip(root.path(), ""));
    let [update] = &done.expect("updated")[..] else { panic!("one album") };
    assert_eq!(update.share.folder, "F1");
    assert_eq!(update.sent, 0, "a.jpg is not in this library");
    assert!(update.failed[0].starts_with("a.jpg: "), "{:?}", update.failed);
    assert!(!update.share.sent.contains_key("a.jpg"));
    let gone: BTreeSet<&String> = update.share.sent.keys().collect();
    assert!(gone.is_empty(), "b.jpg's copy was binned");
}

#[test]
fn what_drive_refuses_is_told_and_the_rest_still_done() {
    let (root, mut shell) = shell_over(refusing());
    let (_, done) = updated(&mut shell, trip(root.path(), "F1"));
    let [update] = &done.expect("updated")[..] else { panic!("one album") };
    assert_eq!((update.sent, update.removed, update.received.len()), (1, 0, 0));
    assert_eq!(update.failed.len(), 3, "{:?}", update.failed);
    assert!(update.failed[0].starts_with("sharing with bob@example.com: "));
    assert!(update.failed[1].starts_with("Trip: "), "the old copy stays");
    assert!(update.failed[2].starts_with("beach.jpg: "));
    let share = &update.share;
    assert_eq!((share.untold().len(), share.sent.len(), share.received.len()), (1, 2, 0));
}

#[test]
fn copies_of_photos_not_in_sight_are_neither_binned_nor_forgotten() {
    let web = drive();
    let (root, mut shell) = shell_over(web.clone());
    let mut job = trip(root.path(), "F1");
    job.albums[0].away = ["b.jpg", "never sent.jpg"].map(String::from).into();
    let (_, done) = updated(&mut shell, job);
    let [update] = &done.expect("updated")[..] else { panic!("one album") };
    assert_eq!((update.sent, update.removed), (1, 0));
    assert_eq!(update.share.sent.keys().collect::<Vec<_>>(), ["a.jpg", "b.jpg"]);
    assert!(!binned(&web));
}

#[test]
fn a_photo_whose_new_copy_cannot_be_sent_keeps_its_old_one() {
    let web = drive();
    let (root, mut shell) = shell_over(web.clone());
    std::fs::remove_file(root.path().join("a.jpg")).expect("gone");
    let mut job = trip(root.path(), "F1");
    let old = Sent { id: "OLD".into(), look: "look before".into() };
    job.albums[0].share.sent = [("a.jpg".to_owned(), old.clone())].into();
    let update = updated(&mut shell, job).1.expect("updated").remove(0);
    assert_eq!((update.sent, update.removed, update.failed.len()), (0, 0, 1));
    assert_eq!(update.share.sent["a.jpg"], old, "to be replaced next time");
    assert!(!binned(&web));
}

/// Whether Drive was asked to bin the old copy.
fn binned(web: &Script) -> bool {
    web.1.lock().expect("lock").iter().any(|url| url.contains("files/OLD?"))
}

mod people;
mod records;
