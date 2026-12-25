//! What an import brings is kept with what was there.

use sin_catalog::{Edit, Face, Rating};

use super::*;

fn gains(of: &[(&str, Extras)]) -> Gains {
    of.iter().map(|(path, extras)| (PathBuf::from(path), extras.clone())).collect()
}

#[test]
fn what_is_kept_joins_what_was_there() {
    let root = library(&["a.jpg", "b.jpg"]);
    let area = sin_catalog::Area::from_fractions(0.5, 0.5, 0.1, 0.1);
    let mut before = Meta { people: vec![Face { name: "Ann".into(), area }], ..Meta::default() };
    Edit::Rate(Rating::new(4).expect("stars")).apply(&mut before);
    write_meta(root.path(), Path::new("a.jpg"), &before).expect("write");
    let mut albums = Albums::default();
    albums.add("Paris", [Path::new("b.jpg")]);
    save_albums(root.path(), &albums).expect("albums");
    let more = gains(&[("a.jpg", Extras::new(true, ["ann", "Bo"], ["Paris", "Rome"]))]);
    keep(root.path(), &more).expect("kept");
    let after = read_meta(root.path(), Path::new("a.jpg"));
    assert!(after.favorite && after.rating.stars() == 4);
    let named: Vec<_> = after.people.iter().map(|face| (&*face.name, face.area)).collect();
    assert_eq!(named, [("Ann", area), ("Bo", None)], "the face marked stays the only Ann");
    let albums = load_albums(root.path());
    assert_eq!((albums.count("Paris"), albums.count("Rome")), (2, 1));
    let sidecar = fs::read(root.path().join("a.jpg.xmp")).expect("sidecar");
    keep(root.path(), &more).expect("kept again");
    assert_eq!(fs::read(root.path().join("a.jpg.xmp")).expect("sidecar"), sidecar);
}

#[test]
fn what_a_photo_says_of_itself_is_not_lost_to_its_first_sidecar() {
    let photo = crate::sidecar::tests::saying();
    let root = library(&[]);
    put(root.path(), "a.jpg", &photo);
    keep(root.path(), &gains(&[("a.jpg", Extras::new(true, [], []))])).expect("kept");
    let after = read_meta(root.path(), Path::new("a.jpg"));
    assert_eq!((after.rating.stars(), after.favorite), (3, true));
    assert_eq!(fs::read(root.path().join("a.jpg")).expect("photo"), photo, "left as it was");
}

#[test]
fn what_cannot_be_kept_is_told_and_the_rest_is_kept() {
    let root = library(&["a.jpg"]);
    let starred = || Extras::new(true, [], []);
    let one = keep(root.path(), &gains(&[("a.jpg", starred()), ("gone.jpg", starred())]));
    assert_eq!(one, Err("gone.jpg: the photo is gone".to_owned()));
    assert!(read_meta(root.path(), Path::new("a.jpg")).favorite);
    put(root.path(), ".original-sin/albums.json", b"damaged");
    let gone = Extras::new(true, [], ["Paris"]);
    let more = gains(&[("gone.jpg", gone.clone()), ("lost.jpg", gone)]);
    let both = keep(root.path(), &more).expect_err("neither");
    assert!(both.starts_with("albums: ") && both.contains("2 photos, such as gone.jpg"), "{both}");
    let file = root.path().join(".original-sin/albums.json");
    assert_eq!(fs::read(file).expect("albums"), b"damaged", "never written over");
}
