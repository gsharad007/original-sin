use std::fs;
use std::io::Cursor;

use exif::{Field, In, Reader, Tag, Value};
use image::{DynamicImage, RgbImage};
use sin_catalog::Meta;
use sin_catalog::Tag as Keyword;
use sin_engine::Cancel;

use super::*;

/// The camera, lens and artist a JPEG names.
fn camera() -> [Field; 4] {
    let text = |tag, value: &str| Field {
        tag,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![value.as_bytes().to_vec()]),
    };
    [
        text(Tag::Make, "Fujifilm"),
        text(Tag::Model, "X-T5"),
        text(Tag::LensModel, "XF16-55mm"),
        text(Tag::Artist, "Not kept"),
    ]
}

/// A JPEG whose EXIF names its camera and lens.
fn camera_jpeg() -> Vec<u8> {
    let fields = camera();
    let jpeg = sin_imaging::picture::encode_jpeg(&DynamicImage::from(RgbImage::new(4, 4)), 90);
    sin_engine::fixture::with_exif(&jpeg, &fields)
}

fn picture() -> Deep {
    let small = |value: u32| u16::try_from(value).expect("small");
    Deep::from_fn(40, 30, |x, y| Rgb([small(x) * 1600, small(y) * 2100, 65535 - small(x) * 7]))
}

fn origin() -> Origin {
    let meta = Meta {
        tags: [Keyword::parse("mountains").expect("tag")].into(),
        caption: Some("Dawn".into()),
        ..Meta::default()
    };
    Origin {
        relative: "trip/a.jpg".into(),
        taken: LocalSecond::parse_exif("2024:07:14 05:12:30"),
        place: Place::try_new(46.5, 8.25, None),
        camera: Camera::parse("X-T5"),
        xmp: Some(sin_catalog::xmp::write(None, &meta)),
    }
}

/// How something is made of the camera's JPEG.
fn making(what: &str) -> Making {
    let content = sin_engine::hash_of(&camera_jpeg());
    let source = Source { content, rotation: Rotation::quarter_turns(1), origin: origin() };
    of_all(what, &[source], 0)
}

#[test]
fn which_photo_the_others_were_fitted_to_is_counted_from_one() {
    let source = Source {
        content: sin_engine::hash_of(b""),
        rotation: Rotation::default(),
        origin: origin(),
    };
    let made = of_all("HDR", &[source.clone(), source.clone(), source], 2);
    assert_eq!((made.value("Reference"), made.originals.len()), (Some(3), 3));
}

/// A library with the camera's JPEG in `trip`, and a photo made from it.
fn made(kind: &str, format: Format) -> (tempfile::TempDir, Facts) {
    let root = tempfile::tempdir().expect("tempdir");
    fs::create_dir(root.path().join("trip")).expect("folder");
    fs::write(root.path().join("trip/a.jpg"), camera_jpeg()).expect("jpeg");
    let facts = save(root.path(), &picture(), &origin(), &making(kind), format).expect("saved");
    (root, facts)
}

fn ascii(exif: &exif::Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    Some(field.display_value().to_string().trim_matches('"').to_owned())
}

/// The saved file's bytes, and the picture decoded from them.
fn read_back(root: &tempfile::TempDir, facts: &Facts) -> (Vec<u8>, Deep) {
    let bytes = fs::read(root.path().join(&facts.path)).expect("read");
    let read = sin_imaging::picture::decode(&bytes, &facts.path).expect("decoded").into_rgb16();
    (bytes, read)
}

#[test]
fn a_made_photo_is_saved_beside_its_origin_with_its_details() {
    let (root, facts) = made("HDR", Format::Tiff);
    assert_eq!(facts.path, PathBuf::from("trip/a (HDR).tif"));
    let (bytes, read) = read_back(&root, &facts);
    assert_eq!(read, picture(), "16 bits, kept exactly");
    exif_kept(&bytes);
    let said = facts.said.as_deref().expect("said");
    let said = (said.tags.clone(), said.caption.as_deref());
    assert_eq!(said, (vec!["mountains".to_owned()], Some("Dawn")));
    assert_eq!(sin_catalog::xmp::making_in(&bytes), Some(making("HDR")));
    let told = (facts.local, facts.place, facts.camera.clone(), facts.shape);
    let wanted = (origin().taken, origin().place, origin().camera, Dimensions::try_new(40, 30));
    assert_eq!(told, wanted);
    assert_eq!(facts.content, ContentHash::from_bytes(*blake3::hash(&bytes).as_bytes()));
}

/// The camera, lens, date and place are in the made photo's EXIF, and
/// nothing else of the origin's.
fn exif_kept(bytes: &[u8]) {
    let exif = Reader::new().read_from_container(&mut Cursor::new(bytes)).expect("exif");
    let found = [Tag::Make, Tag::Model, Tag::LensModel, Tag::DateTimeOriginal, Tag::Artist]
        .map(|tag| ascii(&exif, tag));
    let wanted =
        ["Fujifilm", "X-T5", "XF16-55mm", "2024-07-14 05:12:30"].map(|v| Some(v.to_owned()));
    assert_eq!(found[..4], wanted, "the camera, lens and date are kept");
    assert_eq!(found[4], None, "only the camera and lens are copied");
    assert!(exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some(), "and the place");
}

#[test]
fn a_large_made_photo_is_saved_as_a_jpeg_with_its_details() {
    let (root, facts) = made("Panorama", Format::Jpeg);
    assert_eq!(facts.path, PathBuf::from("trip/a (Panorama).jpg"));
    let (bytes, read) = read_back(&root, &facts);
    let worst = read.as_raw().iter().zip(picture().as_raw()).map(|(a, b)| a.abs_diff(*b)).max();
    assert!(worst < Some(2500), "{worst:?}");
    exif_kept(&bytes);
    let said = facts.said.as_deref().expect("said");
    assert_eq!(
        (said.tags.clone(), said.caption.as_deref()),
        (vec!["mountains".to_owned()], Some("Dawn"))
    );
    assert_eq!(sin_catalog::xmp::making_in(&bytes), Some(making("Panorama")));
}

#[test]
fn a_second_merge_takes_a_new_name_and_a_missing_origin_still_saves() {
    let root = tempfile::tempdir().expect("tempdir");
    let bare = Origin { relative: "b.png".into(), ..Origin::default() };
    let first = save(root.path(), &picture(), &bare, &making("HDR"), Format::Tiff).expect("first");
    let second =
        save(root.path(), &picture(), &bare, &making("HDR"), Format::Tiff).expect("second");
    assert_eq!((first.path, second.path), ("b (HDR).tif".into(), "b (HDR) (2).tif".into()));
    assert_eq!((second.local, second.camera, second.said), (None, None, None));
    let jpeg =
        save(root.path(), &picture(), &bare, &making("Panorama"), Format::Jpeg).expect("jpeg");
    assert_eq!(jpeg.path, PathBuf::from("b (Panorama).jpg"), "with nothing to say");
}

#[test]
fn a_scan_finds_in_the_file_what_the_library_was_told() {
    let (root, told) = made("HDR", Format::Tiff);
    let index =
        sin_engine::index(root.path(), sin_engine::Memory::default(), &Cancel::default(), &|_| {})
            .expect("index");
    let found = index.facts.iter().find(|facts| facts.path == told.path).expect("scanned");
    assert_eq!(
        (found.local, found.camera.clone(), found.shape),
        (told.local, told.camera, told.shape)
    );
    let (place, wanted) = (found.place.expect("place"), told.place.expect("place"));
    assert!((place.latitude() - wanted.latitude()).abs() < 1e-4, "{place:?}");
    assert!((place.longitude() - wanted.longitude()).abs() < 1e-4, "{place:?}");
    assert_eq!(found.said.as_deref().map(|said| said.tags.clone()), Some(vec!["mountains".into()]));
}

#[test]
fn the_details_are_a_segment_that_gives_its_own_length() {
    let segment = exif_segment(&camera()).expect("segment");
    let [0xFF, 0xE1, high, low, payload @ ..] = &segment[..] else { panic!("a marker") };
    assert_eq!(usize::from(u16::from_be_bytes([*high, *low])), payload.len() + 2);
}

#[test]
fn a_picture_too_wide_for_a_jpeg_is_refused() {
    let wide = jpeg(&Deep::new(65_536, 1), &[], (None, &making("panorama")));
    assert!(wide.is_err_and(|why| why.to_string().contains("too large")));
}
