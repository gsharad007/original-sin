//! Photos sent to Google under names without an ending, whose files beside
//! them have none either.

use std::path::Path;

use sin_core::Gains;

mod support;
use support::{jpeg, put, roots, run_quick, world};

const NAMED: &str = "Mobile Upload.supplemental-metadata.json";

fn about(title: &str, caption: &str) -> Vec<u8> {
    let taken = r#""photoTakenTime":{"timestamp":"1710000000"}"#;
    format!(r#"{{"title":"{title}","description":"{caption}",{taken}}}"#).into_bytes()
}

/// What a Takeout with these files says of its photos.
fn told(files: &[(&str, Vec<u8>)]) -> Gains {
    let world = world();
    for (name, bytes) in files {
        put(world.takeout.path(), name, bytes);
    }
    run_quick(&roots(world.library.path(), world.takeout.path())).keepsakes.brought
}

fn caption<'a>(told: &'a Gains, photo: &str) -> Option<&'a str> {
    told.get(Path::new(photo))?.caption.as_deref()
}

#[test]
fn a_file_named_without_the_ending_tells_of_the_photo() {
    let told = told(&[
        ("Mobile Upload.jpg", jpeg(40, 30, 1)),
        (NAMED, about("Mobile Upload", "First")),
        ("Mobile Upload(1).jpg", jpeg(40, 30, 2)),
        ("Harbour.png", b"of another name".to_vec()),
        ("Mobile Upload.supplemental-metadata(1).json", about("Mobile Upload", "Second")),
    ]);
    assert_eq!(caption(&told, "Mobile Upload.jpg"), Some("First"));
    assert_eq!(caption(&told, "Mobile Upload(1).jpg"), Some("Second"));
    assert_eq!(told.values().filter(|extras| extras.taken.is_some()).count(), 2);
}

#[test]
fn a_file_of_another_photo_tells_nothing() {
    let photo = || ("Mobile Upload.jpg", jpeg(40, 30, 1));
    let other = told(&[photo(), (NAMED, about("Harbour", "No"))]);
    assert_eq!(caption(&other, "Mobile Upload.jpg"), None, "its title is another");
    let named = |name| (name, about("Mobile Upload", "No"));
    let unsure = told(&[photo(), ("Mobile Upload.png", b"a png".to_vec()), named(NAMED)]);
    assert_eq!(unsure.values().filter(|extras| extras.caption.is_some()).count(), 0);
}

#[test]
fn a_photo_with_a_file_of_its_own_leaves_the_other_no_doubt() {
    let told = told(&[
        ("Mobile Upload.jpg", jpeg(40, 30, 1)),
        ("Mobile Upload.png", b"a png".to_vec()),
        ("Mobile Upload.png.supplemental-metadata.json", about("Mobile Upload.png", "Its own")),
        (NAMED, about("Mobile Upload", "First")),
    ]);
    assert_eq!(caption(&told, "Mobile Upload.jpg"), Some("First"));
    assert_eq!(caption(&told, "Mobile Upload.png"), Some("Its own"));
}

#[test]
fn an_album_that_only_lists_a_photo_gives_its_caption() {
    let told = told(&[
        ("Photos from 2024/A.jpg", jpeg(40, 30, 1)),
        ("Photos from 2024/A.jpg.json", about("A.jpg", "")),
        ("Paris/A.jpg.json", about("A.jpg", "By the river")),
    ]);
    assert_eq!(caption(&told, "Photos from 2024/A.jpg"), Some("By the river"));
}
