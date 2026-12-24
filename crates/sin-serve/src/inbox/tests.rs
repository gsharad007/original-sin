use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn send(inbox: &Inbox, name: &str, mut bytes: &[u8]) -> Result<Taken, Refused> {
    let length = u64::try_from(bytes.len()).expect("a length");
    let sent = Sent { name, length, changed: Some(1_560_600_000_000), body: &mut bytes };
    inbox.take(sent, |_| false)
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = files(folder)
        .map(|path| path.file_name().expect("a name").to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn inbox() -> (tempfile::TempDir, Inbox) {
    let folder = tempfile::tempdir().expect("temp");
    let inbox = Inbox::new(folder.path().join("new"));
    (folder, inbox)
}

#[test]
fn a_photo_waits_with_its_date_and_never_replaces_another() {
    let (_folder, inbox) = inbox();
    assert_eq!(send(&inbox, "IMG_1.jpg", b"one").expect("taken"), Taken::Waiting);
    assert_eq!(send(&inbox, "IMG_1.jpg", b"two").expect("taken"), Taken::Waiting);
    assert_eq!(names(&inbox.folder), ["IMG_1 (2).jpg", "IMG_1.jpg"]);
    let first = inbox.folder.join("IMG_1.jpg");
    assert_eq!(fs::read(&first).expect("read"), b"one");
    let changed = fs::metadata(&first).and_then(|data| data.modified()).expect("a date");
    assert_eq!(changed, UNIX_EPOCH + Duration::from_hours(433_500));
}

#[test]
fn a_photo_is_taken_once_while_it_waits_and_not_if_the_library_has_it() {
    let (_folder, inbox) = inbox();
    drop(send(&inbox, "a.jpg", b"one"));
    assert_eq!(send(&inbox, "b.jpg", b"one").expect("taken"), Taken::Known);
    fs::remove_file(inbox.folder.join("a.jpg")).expect("gone");
    assert_eq!(send(&inbox, "b.jpg", b"one").expect("taken"), Taken::Waiting, "sent again");
    let sent = Sent { name: "c.jpg", length: 3, changed: None, body: &mut &b"two"[..] };
    let here = ContentHash::from_bytes(*blake3::hash(b"two").as_bytes());
    let taken = inbox.take(sent, |content| content == here);
    assert_eq!(taken.expect("taken"), Taken::Known);
    assert_eq!(names(&inbox.folder), ["b.jpg"]);
}

#[test]
fn what_is_cut_short_or_no_photo_leaves_nothing() {
    let (_folder, inbox) = inbox();
    let cut = Sent { name: "a.jpg", length: 9, changed: None, body: &mut &b"one"[..] };
    let refused = inbox.take(cut, |_| false);
    assert!(matches!(refused, Err(Refused::Failed(_))));
    for name in ["a.exe", "jpg", "", "a.jpg.exe", "a."] {
        assert!(matches!(send(&inbox, name, b"one"), Err(Refused::Unfit)), "{name}");
    }
    let vast = Sent { name: "a.jpg", length: MOST + 1, changed: None, body: &mut &b""[..] };
    assert!(matches!(inbox.take(vast, |_| false), Err(Refused::Unfit)));
    assert_eq!(names(&inbox.folder), Vec::<String>::new());
}

#[test]
fn no_name_leads_out_of_the_folder() {
    for (sent, kept) in [
        ("../../etc/a.jpg", "a.jpg"),
        ("C:\\Users\\ada\\a.JPG", "a.JPG"),
        (".hidden.png", "hidden.png"),
        ("a:b?.heic", "a_b_.heic"),
        ("..jpg", "photo.jpg"),
    ] {
        assert_eq!(name(sent).as_deref(), Some(kept), "{sent}");
    }
    let long = name(&format!("{}.jpg", "x".repeat(500))).expect("a name");
    assert_eq!(long.len(), NAME + 4);
}

#[test]
fn what_waits_is_moved_away_to_be_imported_and_parts_are_left() {
    let (folder, inbox) = inbox();
    drop(send(&inbox, "a.jpg", b"one"));
    drop(send(&inbox, "b.mp4", b"two"));
    fs::write(inbox.folder.join("7.part"), "half").expect("write");
    let to = folder.path().join("importing");
    fs::create_dir(&to).expect("mkdir");
    fs::write(to.join("a.jpg"), "older").expect("write");
    assert_eq!(waiting(&inbox.folder), 2);
    take(&inbox.folder, &to).expect("moved");
    assert_eq!(names(&to), ["a (2).jpg", "a.jpg", "b.mp4"]);
    assert_eq!(fs::read(to.join("a.jpg")).expect("read"), b"older");
    assert_eq!((waiting(&inbox.folder), names(&inbox.folder)), (0, vec!["7.part".to_owned()]));
    drop(Inbox::new(inbox.folder.clone()));
    assert_eq!(names(&inbox.folder), Vec::<String>::new(), "swept when it opens again");
}
