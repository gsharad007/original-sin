//! Photos an earlier version of this app wrote into since the last backup.

use super::*;

/// Changes a file as writing details into it did: same size, same time.
pub(crate) fn rewrite(path: &Path, bytes: &[u8], scans: &Path) {
    let time = fs::metadata(path).and_then(|m| m.modified()).expect("time");
    fs::create_dir_all(scans).expect("scans");
    let record = scans.join("written.txt");
    let before = fs::read_to_string(&record).unwrap_or_else(|_| "0123\n".to_owned());
    let named = sin_engine::Written::named(path);
    write(&record, format!("{before}{named}\n").as_bytes());
    write(path, bytes);
    File::options().write(true).open(path).and_then(|f| f.set_modified(time)).expect("dated");
}

#[test]
fn a_quick_backup_takes_what_was_written_into_photos_once() {
    let (top, library, backup) = places();
    let (scans, photo) = (top.path().join("scans"), library.join("2024/a.jpg"));
    let plan =
        |backup| Plan { library: &library, backup, stamp: "s", deep: false, scans: Some(&scans) };
    let quick = |backup| back_up(plan(backup), &[], &Cancel::default(), &|_, _| {}).expect("ok");
    assert_eq!(quick(&backup).added, 3);
    rewrite(&photo, b"photo A", &scans);
    let other = top.path().join("other disk");
    fs::create_dir_all(&other).expect("other");
    assert_eq!(quick(&other).added, 3);
    assert_eq!(quick(&backup).replaced, 1, "another disk's backup does not stand for this one's");
    assert_eq!(fs::read(backup.join("2024/a.jpg")).expect("copy"), b"photo A");
    let time = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).expect("time");
    write(&photo, b"photo B");
    let same = File::options().write(true).open(&photo).expect("open");
    same.set_modified(time(&backup.join("2024/a.jpg"))).expect("dated");
    assert_eq!(quick(&backup).replaced, 0, "compared once for each time it was written into");
    rewrite(&photo, b"photo C", &scans);
    assert_eq!(quick(&backup).replaced, 1);
}
