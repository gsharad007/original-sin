//! Saves of several kinds, photos and libraries that wait together.

use super::*;

/// A folder, and a library in it that cannot be saved in as a file has its
/// name.
fn unsavable() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().expect("temp");
    let library = root.path().join("library");
    std::fs::write(&library, "in the way").expect("a file");
    (root, library)
}

#[test]
fn albums_that_could_not_be_saved_are_saved_as_they_were_last() {
    let (_root, library) = unsavable();
    let mut unsaved = Unsaved::default();
    let mut albums = Albums::default();
    for name in ["Sea", "Snow"] {
        albums.add(name, [Path::new("a.jpg")]);
        assert!(unsaved.save(Save::Albums(library.clone(), albums.clone())).is_err());
    }
    assert_eq!(unsaved.left_in(&library).len(), 1);
    std::fs::remove_file(&library).expect("out of the way");
    unsaved.retry();
    assert!(unsaved.is_empty());
    assert_eq!(sin_library::load_albums(&library), albums);
}

#[test]
fn what_an_import_brought_is_added_once_what_waited_is_saved() {
    let (_root, library) = unsavable();
    let (mut unsaved, photo) = (Unsaved::default(), Path::new("a.jpg"));
    let mut albums = Albums::default();
    albums.add("Sea", [photo]);
    assert!(unsaved.save(Save::Albums(library.clone(), albums)).is_err());
    let brought = sin_core::Extras::new(false, [], ["Snow"]);
    let gains = Gains::from([(photo.to_path_buf(), brought)]);
    assert!(unsaved.save(Save::Gains(library.clone(), gains)).is_err());
    std::fs::remove_file(&library).expect("out of the way");
    unsaved.retry();
    let albums = sin_library::load_albums(&library);
    assert_eq!((albums.albums_of(photo), unsaved.is_empty()), (vec!["Sea", "Snow"], true));
}

/// A library of three photos where nothing can be saved of any of them, and
/// what was tried in vain.
fn stuck() -> (tempfile::TempDir, Unsaved) {
    let root = tempfile::tempdir().expect("temp");
    let items = photos(root.path(), 3);
    for (name, ..) in &items {
        let sidecar = format!("{}.xmp", name.display());
        std::fs::create_dir(root.path().join(sidecar)).expect("in the way");
    }
    let mut unsaved = Unsaved::default();
    assert!(unsaved.save(Save::Meta(root.path().into(), items, None)).is_err());
    (root, unsaved)
}

fn named(unsaved: &Unsaved, root: &Path) -> Vec<String> {
    let left = unsaved.left_in(root).into_iter();
    left.map(|(photo, _)| photo.display().to_string()).collect()
}

fn brought(root: &Path, name: &str, album: &str) -> Save {
    let extras = sin_core::Extras::new(false, [], [album]);
    Save::Gains(root.into(), Gains::from([(name.into(), extras)]))
}

#[test]
fn what_imports_brought_waits_behind_a_photo_and_none_of_it_is_lost() {
    let (root, mut unsaved) = stuck();
    let root = root.path();
    for (name, album) in [("0.jpg", "Sea"), ("1.jpg", "Snow")] {
        let why = unsaved.save(brought(root, name, album)).expect_err("it has to wait");
        assert!(why.starts_with("0.jpg: "), "{why}");
    }
    assert_eq!(named(&unsaved, root).len(), 5, "three photos and two imports");
    for name in ["0.jpg.xmp", "1.jpg.xmp", "2.jpg.xmp"] {
        std::fs::remove_dir(root.join(name)).expect("out of the way");
    }
    unsaved.retry();
    let albums = sin_library::load_albums(root);
    let saved = ["0.jpg", "1.jpg"].map(|name| albums.albums_of(Path::new(name)));
    assert_eq!((saved, unsaved.is_empty()), ([vec!["Sea"], vec!["Snow"]], true));
}

#[test]
fn albums_wait_for_no_photo() {
    let (root, mut unsaved) = stuck();
    let mut albums = Albums::default();
    albums.add("Sea", [Path::new("0.jpg")]);
    assert_eq!(unsaved.save(Save::Albums(root.path().into(), albums.clone())), Ok(0));
    assert_eq!(sin_library::load_albums(root.path()), albums);
}

#[test]
fn a_photo_gone_from_its_folder_is_named_no_more_but_one_on_a_missing_disk_is() {
    let (root, mut unsaved) = stuck();
    std::fs::remove_file(root.path().join("1.jpg")).expect("gone");
    assert_eq!(named(&unsaved, root.path()), ["0.jpg", "2.jpg"]);
    let disk = root.path().join("disk");
    std::fs::write(&disk, "in the way").expect("a file");
    let item = (PathBuf::from("0.jpg"), 0, starred().into());
    assert!(unsaved.save(Save::Meta(disk.clone(), vec![item], None)).is_err());
    std::fs::remove_file(&disk).expect("unplugged");
    assert_eq!(named(&unsaved, &disk), ["0.jpg"]);
}

#[test]
fn only_what_is_said_of_a_deleted_copy_is_let_go() {
    let (root, mut unsaved) = stuck();
    let root = root.path();
    let copy = |name: &str, copy| (PathBuf::from(name), copy, starred().into());
    let copies = vec![copy("0.jpg", 1), copy("0.jpg", 2), copy("1.jpg", 1)];
    for (name, copy, _) in &copies {
        let sidecar = format!("{}.copy{copy}.xmp", name.display());
        std::fs::create_dir(root.join(sidecar)).expect("in the way");
    }
    assert!(unsaved.save(Save::Meta(root.into(), copies, None)).is_err());
    let done = [(PathBuf::from("0.jpg"), Ok(()))];
    unsaved.follow(root, &Job::Forget(vec![("0.jpg".into(), vec![1])]), &done);
    assert_eq!(named(&unsaved, root), ["0.jpg", "0.jpg", "1.jpg", "1.jpg", "2.jpg"]);
}

#[test]
fn a_photo_of_the_same_name_in_another_library_waits_on() {
    let ((here, mut unsaved), (there, _)) = (stuck(), stuck());
    let item = (PathBuf::from("0.jpg"), 0, starred().into());
    assert!(unsaved.save(Save::Meta(there.path().into(), vec![item], None)).is_err());
    unsaved.follow(here.path(), &Job::Trash(vec!["0.jpg".into()]), &[("0.jpg".into(), Ok(()))]);
    assert_eq!(named(&unsaved, here.path()), ["1.jpg", "2.jpg"]);
    assert_eq!(named(&unsaved, there.path()), ["0.jpg"]);
}
