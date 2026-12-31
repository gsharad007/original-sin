use std::path::Path;
use std::sync::mpsc::channel;

use sin_catalog::Meta;

use super::*;
use crate::shell::tests::{Inbox, hear, post};

mod again;

fn starred() -> Meta {
    Meta { favorite: true, ..Meta::default() }
}

fn photos(root: &Path, count: usize) -> Vec<Item> {
    let names = (0..count).map(|n| PathBuf::from(format!("{n}.jpg")));
    names
        .map(|name| {
            std::fs::write(root.join(&name), b"photo").expect("a photo");
            (name, 0, starred().into())
        })
        .collect()
}

fn is_starred(root: &Path, name: &str) -> bool {
    sin_library::read_meta(root, Path::new(name)).favorite
}

#[test]
fn a_photo_that_cannot_be_saved_does_not_hold_up_the_rest() {
    let root = tempfile::tempdir().expect("temp");
    let items = photos(root.path(), 4);
    let block = |name: &str| {
        std::fs::create_dir_all(root.path().join(name).join("in the way")).expect("a folder");
    };
    block("1.jpg.xmp");
    let save = |items| Unsaved::default().save(Save::Meta(root.path().into(), items, None));
    let one = save(items.clone());
    assert!(one.is_err_and(|why| why.starts_with("1.jpg: ")));
    assert!(["0.jpg", "2.jpg", "3.jpg"].iter().all(|name| is_starred(root.path(), name)));
    std::fs::remove_file(root.path().join("2.jpg.xmp")).expect("a sidecar");
    block("2.jpg.xmp");
    let two = save(items);
    assert!(two.is_err_and(|why| why.starts_with("2 photos, such as 1.jpg: ")));
}

#[test]
fn closing_waits_until_everything_is_saved() {
    let root = tempfile::tempdir().expect("temp");
    let items = photos(root.path(), 300);
    let (post, inbox) = post();
    let writer = Writer::start(post);
    for item in items {
        writer.write((root.path().into(), None), vec![item]);
    }
    drop((inbox, writer));
    assert!((0..300).all(|n| is_starred(root.path(), &format!("{n}.jpg"))));
}

#[test]
fn a_library_is_read_after_the_saves_asked_for_before() {
    let root = tempfile::tempdir().expect("temp");
    let items = photos(root.path(), 300);
    let (post, _inbox) = post();
    let writer = Writer::start(post);
    writer.write((root.path().into(), None), items);
    let (tell, told) = channel();
    let last = root.path().to_path_buf();
    writer.then(move |_| tell.send(is_starred(&last, "299.jpg")).expect("heard"));
    assert_eq!(told.recv(), Ok(true));
}
