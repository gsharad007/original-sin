//! The record of what was shared, kept in the library it belongs to.

use super::*;

#[test]
fn what_was_updated_is_kept_in_a_library_since_left() {
    let root = tempfile::tempdir().expect("temp");
    let ann = BTreeSet::from(["ann@example.com".to_owned()]);
    let mut shares = sin_catalog::Shares::default();
    shares.set("Trip", Share::new(ann.clone(), false));
    sin_library::save_shares(root.path(), &shares).expect("saved");
    let mut share = Share { folder: "F1".into(), ..Share::default() };
    share.sent_copy("a.jpg", "NEW", "look a");
    let received = vec![PathBuf::from("Shared albums/Trip/beach.jpg")];
    let update = Update { name: "Trip".into(), share, received, ..Update::default() };
    let gone = Update { name: "No longer shared".into(), ..Update::default() };
    let updates = vec![update, gone];
    let mut shell = shell();
    let keep = library::Cmd::KeepUpdates { root: root.path().into(), updates };
    shell.run(Cmd::Library(keep), &egui::Context::default());
    assert_eq!(super::saved_result(&shell), Ok(0));
    let kept = sin_library::load_shares(root.path());
    let trip = kept.get("Trip").expect("still shared");
    assert_eq!((trip.folder.as_str(), &trip.people, trip.sent.len()), ("F1", &ann, 1));
    assert_eq!(kept.names().count(), 1);
    assert_eq!(sin_library::load_albums(root.path()).count("Trip"), 1, "with what family added");
}

#[test]
fn what_an_import_brought_is_kept_in_the_library() {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join("a.jpg"), b"photo").expect("a photo");
    let extras = sin_core::Extras::new(true, [], ["Paris"]);
    let mut shell = shell();
    let mut keep = |photo: &str| {
        let gains = [(PathBuf::from(photo), extras.clone())].into();
        let keep = library::Cmd::KeepGains { root: root.path().into(), gains };
        shell.run(Cmd::Library(keep), &egui::Context::default());
        super::saved_result(&shell)
    };
    assert_eq!(keep("a.jpg"), Ok(0));
    assert!(sin_library::read_meta(root.path(), std::path::Path::new("a.jpg")).favorite);
    assert_eq!(sin_library::load_albums(root.path()).count("Paris"), 1);
    assert_eq!(keep("gone.jpg"), Err("gone.jpg: the photo is gone".to_owned()));
}

#[test]
fn the_shared_albums_record_is_saved_in_the_library() {
    let root = tempfile::tempdir().expect("temp");
    let mut shares = sin_catalog::Shares::default();
    shares.set("Trip", Share::new(BTreeSet::from(["ann@example.com".to_owned()]), false));
    let mut shell = shell();
    let save = library::Cmd::SaveShares { root: root.path().into(), shares: shares.clone() };
    shell.run(Cmd::Library(save), &egui::Context::default());
    assert_eq!(super::saved_result(&shell), Ok(0));
    assert_eq!(sin_library::load_shares(root.path()), shares);
}
