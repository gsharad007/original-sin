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
    assert!(matches!(send(&inbox, "a.jpg", b""), Err(Refused::Unfit)), "nothing in it");
    let vast = Sent { name: "a.jpg", length: MOST + 1, changed: None, body: &mut &b""[..] };
    assert!(matches!(inbox.take(vast, |_| false), Err(Refused::Unfit)));
    assert_eq!(names(&inbox.folder), Vec::<String>::new());
}

/// Something sent that has another inbox open in the same folder as it is
/// read, and another photo sent there.
struct Reopening<'a>(&'a Path, &'a [u8]);

impl Read for Reopening<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.1.len() == 3 {
            let other = Inbox::new(self.0.into());
            assert_eq!(send(&other, "b.jpg", b"two").expect("taken"), Taken::Waiting);
        }
        self.1.read(&mut into[..1])
    }
}

#[test]
fn a_photo_on_its_way_arrives_whole_though_the_door_is_opened_anew() {
    let (_folder, inbox) = inbox();
    let mut body = Reopening(&inbox.folder, b"one");
    let sent = Sent { name: "a.jpg", length: 3, changed: None, body: &mut body };
    assert_eq!(inbox.take(sent, |_| false).expect("taken"), Taken::Waiting);
    assert_eq!(names(&inbox.folder), ["a.jpg", "b.jpg"]);
    assert_eq!(fs::read(inbox.folder.join("a.jpg")).expect("read"), b"one");
    assert_eq!(fs::read(inbox.folder.join("b.jpg")).expect("read"), b"two");
}

#[test]
fn an_old_photo_that_has_just_arrived_is_not_taken_for_one_given_up() {
    let (_folder, inbox) = inbox();
    let old = Some(1_560_600_000_000);
    let sent = Sent { name: "a.jpg", length: 3, changed: old, body: &mut &b"one"[..] };
    let reopen = |_| {
        drop(Inbox::new(inbox.folder.clone()));
        false
    };
    assert_eq!(inbox.take(sent, reopen).expect("taken"), Taken::Waiting);
    assert_eq!(names(&inbox.folder), ["a.jpg"]);
}

#[test]
fn a_part_that_got_its_own_name_leaves_the_next_one_alone() {
    let (_folder, inbox) = inbox();
    let mut first = inbox.part().expect("a part");
    first.write(Sent { name: "", length: 3, changed: None, body: &mut &b"one"[..] }).expect("sent");
    let place = first.settle(&inbox.folder, "a.jpg").expect("named");
    let next = inbox.part().expect("a part");
    assert_eq!(names(&inbox.folder), ["a.jpg", "arriving.part"]);
    drop(next);
    assert_eq!((names(&inbox.folder), place), (vec!["a.jpg".into()], inbox.folder.join("a.jpg")));
}

#[test]
fn a_photo_with_a_date_past_all_time_is_taken_in() {
    let (_folder, inbox) = inbox();
    let sent = Sent { name: "a.jpg", length: 3, changed: Some(u64::MAX), body: &mut &b"one"[..] };
    assert_eq!(inbox.take(sent, |_| false).expect("taken"), Taken::Waiting);
    assert_eq!(names(&inbox.folder), ["a.jpg"]);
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
    let half = inbox.folder.join("arriving.part");
    fs::write(&half, "half").expect("write");
    let to = folder.path().join("importing");
    fs::create_dir(&to).expect("mkdir");
    fs::write(to.join("a.jpg"), "older").expect("write");
    assert_eq!(waiting(&inbox.folder), 2);
    take(&inbox.folder, &to).expect("moved");
    assert_eq!(names(&to), ["a (2).jpg", "a.jpg", "b.mp4"]);
    assert_eq!(fs::read(to.join("a.jpg")).expect("read"), b"older");
    assert_eq!(
        (waiting(&inbox.folder), names(&inbox.folder)),
        (0, vec!["arriving.part".to_owned()])
    );
    drop(Inbox::new(inbox.folder.clone()));
    assert_eq!(names(&inbox.folder).len(), 1, "it may still be on its way");
    let file = fs::File::options().write(true).open(half).expect("open");
    file.set_modified(UNIX_EPOCH + Duration::from_hours(433_500)).expect("dated");
    drop(Inbox::new(inbox.folder.clone()));
    assert_eq!(names(&inbox.folder), Vec::<String>::new(), "swept when it opens again");
}

#[test]
fn a_name_held_for_a_photo_about_to_move_there_is_no_photo_yet() {
    let (folder, inbox) = inbox();
    drop(send(&inbox, "a.jpg", b"one"));
    fs::write(inbox.folder.join("b.jpg"), b"").expect("held");
    assert_eq!(waiting(&inbox.folder), 1);
    let away = folder.path().join("away");
    take(&inbox.folder, &away).expect("moved");
    assert_eq!((names(&away), names(&inbox.folder)), (vec!["a.jpg".into()], vec!["b.jpg".into()]));
}

#[test]
fn a_photo_that_waits_since_before_is_not_taken_again() {
    let (_folder, inbox) = inbox();
    drop(send(&inbox, "a.jpg", b"one"));
    let again = Inbox::new(inbox.folder.clone());
    assert_eq!(send(&again, "b.jpg", b"one").expect("taken"), Taken::Known);
    assert_eq!(send(&again, "b.jpg", b"two").expect("taken"), Taken::Waiting, "of its size");
    fs::remove_file(inbox.folder.join("a.jpg")).expect("gone");
    assert_eq!(send(&again, "c.jpg", b"one").expect("taken"), Taken::Waiting, "sent again");
}
