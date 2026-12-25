use super::*;

#[test]
fn the_newest_of_two_backups_on_one_day_is_the_later_one() {
    let mut library = twice();
    for (folder, time) in [("/one", "18-00"), ("/two", "09-30")] {
        let when = format!("2026-12-09 {time} UTC");
        let ended = Report { folder: folder.into(), when, ..report(Ok(summary(1, 0, 0))) };
        drop(library.backup(Msg::Done(Box::new(ended))));
    }
    let newest = library.backups.newest(Path::new("/lib")).map(|one| one.folder.clone());
    assert_eq!(newest, Some("/one".into()));
}

#[test]
fn a_place_forgotten_while_backups_wait_leaves_only_its_own_out() {
    let (lib, other) = (Path::new("/lib"), Path::new("/other"));
    let mut backups = twice().backups;
    backups.add(other.into(), Place { folder: "/one".into(), last: None });
    backups.again(lib);
    backups.again(other);
    backups.forget(lib, Path::new("/one"));
    let left: Vec<_> = std::iter::from_fn(|| backups.next()).collect();
    let due = |library: &Path, folder: &str| Due {
        library: library.into(),
        folder: folder.into(),
        deep: false,
    };
    assert_eq!(left, [due(lib, "/two"), due(other, "/one")]);
}
