use super::*;

#[test]
fn files_already_here_are_skipped() {
    let folder = tempfile::tempdir().expect("temp");
    fs::write(folder.path().join("a.jpg"), b"hello").expect("seed");
    fs::write(folder.path().join("n.jpg"), b"hello").expect("seed");
    let script = Script::new(&[]);
    let files = [remote("a", "a.jpg", Some(HELLO_MD5))];
    let here = [Fetched::AlreadyHere(folder.path().join("a.jpg"))];
    assert_eq!(fetched(&script, &files, (folder.path(), false)), here);
    fs::write(folder.path().join("a.jpg"), b"other").expect("another of the name");
    fs::write(folder.path().join("a (2).jpg"), b"hello").expect("fetched before");
    let here = [Fetched::AlreadyHere(folder.path().join("a (2).jpg"))];
    assert_eq!(fetched(&script, &files, (folder.path(), false)), here);
    assert_eq!(script.sent(), Vec::<Request>::new());
}

#[test]
fn a_file_drive_gives_no_checksum_of_is_compared_once_fetched() {
    let folder = tempfile::tempdir().expect("temp");
    let target = folder.path().join("n.jpg");
    let files = [remote("n", "n.jpg", None)];
    for (there, expected) in [
        (&b"hello"[..], Fetched::AlreadyHere(target.clone())),
        (b"jello", Fetched::Saved(folder.path().join("n (2).jpg"))),
    ] {
        fs::write(&target, there).expect("seed");
        let script = Script::new(&[("files/n", "hello")]);
        assert_eq!(fetched(&script, &files, (folder.path(), false)), [expected]);
    }
    assert_eq!(fs::read(&target).expect("read"), b"jello", "of the same size, yet another");
    assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 2, "nothing half done");
}
