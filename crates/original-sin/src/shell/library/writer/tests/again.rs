//! What could not be saved is tried again.

use sin_catalog::Rating;

use super::*;

/// A writer in a library of three photos, where nothing can be saved of
/// the one called `1.jpg` until the folder in the way of it is gone.
struct Blocked {
    root: tempfile::TempDir,
    writer: Writer,
    inbox: Inbox,
}

fn blocked() -> Blocked {
    let root = tempfile::tempdir().expect("temp");
    let items = photos(root.path(), 3);
    std::fs::create_dir(root.path().join("1.jpg.xmp")).expect("in the way");
    let (post, inbox) = post();
    let writer = Writer::start(post);
    writer.write((root.path().into(), None), items);
    Blocked { root, writer, inbox }
}

impl Blocked {
    fn clear(&self) {
        std::fs::remove_dir(self.root.path().join("1.jpg.xmp")).expect("out of the way");
    }

    /// What is unsaved in the library once all before is done.
    fn left(&self) -> Vec<String> {
        let (tell, told) = channel();
        let root = self.root.path().to_path_buf();
        self.writer.then(move |unsaved| tell.send(unsaved.left_in(&root)).expect("heard"));
        let left = told.recv().expect("told");
        left.into_iter().map(|(photo, _)| photo.display().to_string()).collect()
    }

    fn write(&self, name: &str, meta: Meta) {
        let place = (self.root.path().into(), None);
        self.writer.write(place, vec![(name.into(), 0, meta)]);
    }
}

fn is_saved_after_all(inbox: &Inbox) -> bool {
    hear(inbox, |msg| match msg {
        crate::app::library::Msg::Edit(edit::Msg::SavedAfterAll) => Some(true),
        _ => None,
    })
}

#[test]
fn what_could_not_be_saved_is_tried_again_and_named_until_it_is() {
    let blocked = blocked();
    assert_eq!(blocked.left(), ["1.jpg"]);
    blocked.clear();
    assert_eq!(blocked.left(), Vec::<String>::new());
    assert!(is_starred(blocked.root.path(), "1.jpg") && is_saved_after_all(&blocked.inbox));
}

#[test]
fn a_later_save_that_goes_well_takes_what_waited_along() {
    let blocked = blocked();
    assert_eq!(blocked.left(), ["1.jpg"]);
    blocked.clear();
    blocked.write("2.jpg", Meta::default());
    assert!(is_saved_after_all(&blocked.inbox) && is_starred(blocked.root.path(), "1.jpg"));
}

#[test]
fn what_waited_never_undoes_what_was_said_later() {
    let blocked = blocked();
    assert_eq!(blocked.left(), ["1.jpg"]);
    blocked.clear();
    let two = Rating::new(2).expect("two stars");
    blocked.write("1.jpg", Meta { rating: two, ..Meta::default() });
    assert_eq!(blocked.left(), Vec::<String>::new());
    let meta = sin_library::read_meta(blocked.root.path(), Path::new("1.jpg"));
    assert_eq!((meta.rating, meta.favorite), (two, false));
}

#[test]
fn what_waited_goes_where_its_photo_goes() {
    let root = tempfile::tempdir().expect("temp");
    let (here, items) = (root.path(), photos(root.path(), 2));
    for name in ["0.jpg.xmp", "1.jpg.xmp"] {
        std::fs::create_dir(here.join(name)).expect("in the way");
    }
    let mut unsaved = Unsaved::default();
    assert!(unsaved.save(Save::Meta(here.into(), items, None)).is_err());
    std::fs::create_dir(here.join("trip")).expect("a folder");
    std::fs::rename(here.join("0.jpg"), here.join("trip/0.jpg")).expect("moved");
    let moving = Job::Relocate(vec![("0.jpg".into(), "trip/0.jpg".into())]);
    unsaved.follow(here, &moving, &[("0.jpg".into(), Ok(()))]);
    unsaved.follow(here, &Job::Trash(vec!["1.jpg".into()]), &[("1.jpg".into(), Ok(()))]);
    let left: Vec<PathBuf> = unsaved.left_in(here).into_iter().map(|(photo, _)| photo).collect();
    assert_eq!(left, [PathBuf::from("trip/0.jpg")]);
    unsaved.retry();
    assert!(unsaved.is_empty() && is_starred(here, "trip/0.jpg"));
}

#[test]
fn closing_tries_once_more() {
    let blocked = blocked();
    assert_eq!(blocked.left(), ["1.jpg"]);
    blocked.clear();
    let Blocked { root, writer, inbox } = blocked;
    drop((writer, inbox));
    assert!(is_starred(root.path(), "1.jpg"));
}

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
