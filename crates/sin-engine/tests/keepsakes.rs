//! Reading albums, people and favourites from a Takeout.

use std::path::Path;

use sin_core::{Extras, Gains};

mod support;
use support::{jpeg, put, roots, run_quick, sidecar, world, zip_of};

const ALBUM: &[u8] = br#"{"title":"Paris","access":"protected","date":{"timestamp":"1"}}"#;

/// What the Takeout holding these files says of albums, people and
/// favourites.
fn told(files: &[(&str, &[u8])]) -> Gains {
    let world = world();
    for (name, bytes) in files {
        put(world.takeout.path(), name, bytes);
    }
    let brought = run_quick(&roots(world.library.path(), world.takeout.path())).keepsakes.brought;
    let plain =
        brought.into_iter().map(|(photo, extras)| (photo, Extras { taken: None, ..extras }));
    plain.filter(|(_, extras)| !extras.is_empty()).collect()
}

fn of<'a>(told: &'a Gains, photo: &str) -> Option<&'a Extras> {
    told.get(Path::new(photo))
}

#[test]
fn a_photo_is_in_the_album_of_its_folder_whatever_the_albums_file_is_called() {
    let people = sidecar(1_710_000_000, r#","favorited":true,"people":[{"name":"Ann"}]"#);
    let told = told(&[
        ("Google Photos/Photos from 2024/A.jpg", &jpeg(40, 30, 1)),
        ("Google Photos/Photos from 2024/A.jpg.supplemental-metadata.json", people.as_bytes()),
        ("Google Photos/Photos from 2024/B.jpg", &jpeg(40, 30, 2)),
        ("Google Photos/Paris/A.jpg", &jpeg(40, 30, 1)),
        ("Google Photos/Paris/m\u{e9}tadonn\u{e9}es.json", ALBUM),
    ]);
    let year = of(&told, "Google Photos/Photos from 2024/A.jpg");
    assert_eq!(year, Some(&Extras::new(true, ["Ann"], [])));
    assert_eq!(of(&told, "Google Photos/Paris/A.jpg"), Some(&Extras::new(false, [], ["Paris"])));
    assert_eq!(told.len(), 2, "nothing is said of the rest");
}

/// A Takeout whose album holds only the file about a photo, which these
/// photos of its name and moment may be.
fn listed_only(photos: &[(&str, u8)]) -> Gains {
    let json = sidecar(1_710_000_000, "");
    let mut files = vec![
        ("Paris/metadata.json".to_owned(), ALBUM.to_vec()),
        ("Paris/A.jpg.json".to_owned(), json.clone().into_bytes()),
    ];
    for (name, shade) in photos {
        files.push(((*name).to_owned(), jpeg(40, 30, *shade)));
        files.push((format!("{name}.json"), json.clone().into_bytes()));
    }
    let files: Vec<_> = files.iter().map(|(name, bytes)| (&**name, &**bytes)).collect();
    told(&files)
}

#[test]
fn an_album_that_only_lists_a_photo_finds_it_in_its_year() {
    let told = listed_only(&[("Photos from 2024/A.jpg", 1)]);
    assert_eq!(of(&told, "Photos from 2024/A.jpg"), Some(&Extras::new(false, [], ["Paris"])));
    let same = listed_only(&[("Photos from 2024/A.jpg", 1), ("Trips/A.jpg", 1)]);
    assert_eq!(same.len(), 1, "either of two that are the same file");
    let unsure = listed_only(&[("Photos from 2024/A.jpg", 1), ("Trips/A.jpg", 2)]);
    assert!(unsure.is_empty(), "none where it could be either of two");
}

#[test]
fn a_photo_google_has_in_its_bin_says_so_unless_another_copy_is_in_use() {
    let binned = sidecar(1_710_000_000, r#","trashed":true"#);
    let photo = |shade| jpeg(40, 30, shade);
    let (a, b, c) = (photo(1), photo(2), photo(3));
    let told = told(&[
        ("Google Photos/Trash/A.jpg", &a),
        ("Google Photos/Trash/A.jpg.json", binned.as_bytes()),
        ("Google Photos/Trash/B.jpg", &b),
        ("Google Photos/Photos from 2024/C.jpg", &c),
        ("Google Photos/Photos from 2024/C.jpg.json", binned.as_bytes()),
        ("Google Photos/Paris/C.jpg", &c),
    ]);
    let is_binned = |name| of(&told, name).is_some_and(|extras| extras.is_trashed);
    assert!(is_binned("Google Photos/Trash/A.jpg"));
    assert!(is_binned("Google Photos/Trash/B.jpg"), "by its folder, as nothing is beside it");
    assert!(!is_binned("Google Photos/Photos from 2024/C.jpg"));
}

#[test]
fn an_album_split_between_zips_is_one_album() {
    let world = world();
    let zip = |name: &str, entries: &[(&str, &[u8])]| {
        zip_of(&world.takeout.path().join(name), entries);
    };
    zip("takeout-001.zip", &[("Takeout/Google Photos/Paris/metadata.json", ALBUM)]);
    zip("takeout-002.zip", &[("Takeout/Google Photos/Paris/A.jpg", &jpeg(40, 30, 1))]);
    let found = run_quick(&roots(world.library.path(), world.takeout.path())).keepsakes;
    let photo = "takeout-002.zip/Takeout/Google Photos/Paris/A.jpg";
    assert_eq!(of(&found.brought, photo), Some(&Extras::new(false, [], ["Paris"])));
    assert!(found.known.is_empty());
}

#[test]
fn a_huge_file_is_not_read_for_an_album() {
    let padding = " ".repeat(1 << 20);
    let huge = [ALBUM, padding.as_bytes()].concat();
    let told = told(&[("Paris/A.jpg", &jpeg(40, 30, 1)), ("Paris/metadata.json", &huge)]);
    assert!(told.is_empty());
}

#[test]
fn when_and_where_a_photo_was_taken_is_told_only_by_the_file_beside_it() {
    let world = world();
    let place = r#","description":"The tower","geoData":{"latitude":48.8,"longitude":2.3}"#;
    put(world.takeout.path(), "A.jpg", &jpeg(40, 30, 1));
    put(world.takeout.path(), "A.jpg.json", sidecar(1_710_000_000, place).as_bytes());
    put(world.takeout.path(), "B.jpg", &support::with_exif(&jpeg(40, 30, 2), support::TAKEN));
    let brought = run_quick(&roots(world.library.path(), world.takeout.path())).keepsakes.brought;
    assert_eq!(brought.len(), 1, "nothing is beside the other");
    let told = &brought[Path::new("A.jpg")];
    assert_eq!(told.caption.as_deref(), Some("The tower"));
    assert!(told.taken.is_some() && told.place.is_some());
}
