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

#[test]
fn details_a_photo_there_has_already_are_never_brought() {
    let mine = Meta {
        taken: Some(When::At(LocalSecond::from_unix(5))),
        place: Place::try_new(1.0, 2.0, None),
        caption: Some("Mine".into()),
        ..Meta::default()
    };
    let brought = |mine: Option<&Meta>| {
        let (root, takeout) = (library(&["a.jpg"]), library(&["a.jpg"]));
        put(takeout.path(), "a.jpg.json", SAID);
        if let Some(mine) = mine {
            write_meta(root.path(), Path::new("a.jpg"), mine).expect("written");
        }
        let (_, gains) = compared(root.path(), takeout.path());
        gains.into_values().map(|extras| (extras.taken, extras.place, extras.caption)).next()
    };
    assert!(matches!(brought(None), Some((Some(_), Some(_), Some(_)))), "it had none");
    assert_eq!(brought(Some(&mine)), None);
    let undated = Meta { taken: None, ..mine };
    assert!(matches!(brought(Some(&undated)), Some((Some(_), None, None))));
}

#[test]
fn a_photo_only_put_in_an_album_gets_no_sidecar() {
    let root = library(&["b.jpg"]);
    put(root.path(), "a.jpg", &captioned("2024:03:15 10:20:30", "Tower"));
    let gains = [("a.jpg", Extras::new(false, [], ["Rome"])), ("b.jpg", Extras::new(true, [], []))];
    let gains = gains.map(|(photo, extras)| (PathBuf::from(photo), extras)).into();
    keep(root.path(), &gains).expect("kept");
    assert_eq!(load_albums(root.path()).albums_of(Path::new("a.jpg")), ["Rome"]);
    let beside = |photo: &str| {
        let files = fs::read_dir(root.path()).expect("list").flatten();
        files.filter(|file| file.file_name().to_string_lossy().starts_with(photo)).count()
    };
    assert_eq!((beside("a.jpg"), beside("b.jpg")), (1, 2));
}

#[test]
fn a_photo_picked_or_rejected_is_decided_on_already() {
    let root = library(&["a.jpg"]);
    let mut facts = Facts::bare(
        "a.jpg".into(),
        sin_core::MediaKind::Photo,
        sin_core::ContentHash::from_bytes([1; 32]),
    );
    facts.bytes = 5;
    for (flag, is_decided) in
        [(Flag::Unflagged, false), (Flag::Picked, true), (Flag::Rejected, true)]
    {
        let meta = Meta { flag, ..Meta::default() };
        write_meta(root.path(), Path::new("a.jpg"), &meta).expect("write");
        let said = said_of(root.path(), &facts, &Albums::default());
        assert_eq!(said.is_trashed, is_decided, "{flag:?}");
    }
}

/// What is kept beside these photos, each with one person on it.
fn with_people(root: &Path, photos: &[(&str, &str)]) -> Result<(), String> {
    let of = |(photo, name): &(&str, &str)| (PathBuf::from(photo), Extras::new(true, [*name], []));
    keep(root, &photos.iter().map(of).collect())
}

#[test]
fn photos_that_share_a_sidecar_each_add_to_it() {
    let names: Vec<String> = (0..40).map(|at| format!("{at:02}")).collect();
    let photos: Vec<_> = names.iter().map(|name| format!("{name}.jpg")).collect();
    let raws: Vec<_> = names.iter().map(|name| format!("{name}.cr2")).collect();
    let all: Vec<&str> = photos.iter().chain(&raws).map(String::as_str).collect();
    let root = library(&all);
    let empty = sin_catalog::xmp::write(None, &Meta::default());
    for name in &names {
        put(root.path(), &format!("{name}.xmp"), empty.as_bytes());
    }
    let gains: Vec<(&str, &str)> =
        all.iter().map(|file| (*file, if file.ends_with('2') { "Ann" } else { "Ben" })).collect();
    with_people(root.path(), &gains).expect("kept");
    for photo in &photos {
        let meta = read_meta(root.path(), Path::new(photo));
        assert_eq!(meta.names(), ["Ann", "Ben"].into(), "{photo}");
    }
}

#[test]
fn what_a_photo_says_itself_stays_said_when_it_gains_a_sidecar() {
    let root = library(&[]);
    put(root.path(), "a.jpg", &captioned("2024:03:15 10:20:30", "Its own"));
    with_people(root.path(), &[("a.jpg", "Ann")]).expect("kept");
    let meta = read_meta(root.path(), Path::new("a.jpg"));
    assert_eq!((meta.caption.as_deref(), meta.favorite), (Some("Its own"), true));
    fs::remove_file(root.path().join("a.jpg")).expect("gone");
    let why = with_people(root.path(), &[("a.jpg", "Ben"), ("b.jpg", "Ben")]).expect_err("gone");
    assert!(why.starts_with("2 photos, such as a.jpg: "), "{why}");
}
