//! Writing the details from a sidecar back into a copied photo.
#![expect(clippy::indexing_slicing, reason = "a test stops at the first broken expectation")]
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first broken expectation"
)]

use std::fs;
use std::io::Cursor;

use exif::{In, Tag, Value};
use image::ImageReader;
use sin_core::{Roots, Verdict};
use sin_engine::fixture::{with_app1, with_empty_exif};
use sin_engine::{Cancel, Outcome, Rewritten, ScanOptions, Thoroughness, absolve, scan};

mod support;
use support::{TAKEN, World, jobs_of, jpeg, put, quiet, roots, run_quick, sidecar, with_exif};

const GEO: &str = r#","geoData":{"latitude":48.8584,"longitude":-2.2945,"altitude":35.5},"description":"  Tower  ""#;

fn pixels(bytes: &[u8]) -> Vec<u8> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .into_bytes()
}

fn exif_of(bytes: &[u8]) -> exif::Exif {
    exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).unwrap()
}

fn text(exif: &exif::Exif, tag: Tag) -> String {
    match &exif.get_field(tag, In::PRIMARY).unwrap().value {
        Value::Ascii(parts) => String::from_utf8_lossy(&parts[0]).into_owned(),
        other => panic!("unexpected {other:?}"),
    }
}

/// A Takeout holding `media` as `C.jpg`, with this sidecar.
fn world((media, json): (&[u8], &[u8])) -> World {
    let world = support::world();
    put(world.takeout.path(), "Takeout/Photos from 2024/C.jpg", media);
    put(world.takeout.path(), "Takeout/Photos from 2024/C.jpg.supplemental-metadata.json", json);
    world
}

/// The Takeout holding `media` as `C.jpg`, with a sidecar, copied into the
/// library: the folders, their roots and how each copy went.
fn restored(media: &[u8]) -> (World, Roots, Vec<Outcome>) {
    restored_with((media, sidecar(1_710_000_000, GEO).as_bytes()))
}

/// The same, with this sidecar.
fn restored_with(takeout: (&[u8], &[u8])) -> (World, Roots, Vec<Outcome>) {
    let world = world(takeout);
    let roots = roots(world.library.path(), world.takeout.path());
    let outcomes = absolve(
        &roots,
        (&jobs_of(run_quick(&roots)), &Rewritten::default()),
        &Cancel::default(),
        &quiet,
    );
    (world, roots, outcomes)
}

fn landed(world: &World) -> Vec<u8> {
    fs::read(world.library.path().join("2024/2024-03-09/C.jpg")).unwrap()
}

#[test]
fn a_photo_stripped_of_metadata_gets_its_time_place_and_caption_back() {
    let plain = jpeg(120, 90, 77);
    let (world, _, outcomes) = restored(&plain);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| done.metadata_restored));
    let bytes = landed(&world);
    assert_eq!(pixels(&bytes), pixels(&plain));
    let exif = exif_of(&bytes);
    assert_eq!(text(&exif, Tag::DateTimeOriginal), "2024:03:09 16:00:00");
    assert_eq!(text(&exif, Tag::OffsetTimeOriginal), "+00:00");
    assert_eq!(text(&exif, Tag::GPSLatitudeRef), "N");
    assert_eq!(text(&exif, Tag::GPSLongitudeRef), "W");
    assert_eq!(text(&exif, Tag::ImageDescription), "Tower");
    let Value::Rational(latitude) = &exif.get_field(Tag::GPSLatitude, In::PRIMARY).unwrap().value
    else {
        panic!("latitude is rational")
    };
    let degrees =
        latitude.iter().zip([1.0, 60.0, 3600.0]).map(|(r, d)| r.to_f64() / d).sum::<f64>();
    assert!((degrees - 48.8584).abs() < 1e-4, "{degrees}");
}

#[test]
fn an_empty_exif_block_does_not_stop_the_restoration() {
    let hollow = with_empty_exif(&jpeg(120, 90, 77));
    let (world, _, outcomes) = restored(&hollow);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| done.metadata_restored));
    let exif = exif_of(&landed(&world));
    assert_eq!(text(&exif, Tag::DateTimeOriginal), "2024:03:09 16:00:00");
}

#[test]
fn an_unreadable_exif_block_is_never_thrown_away() {
    let plain = jpeg(120, 90, 77);
    let damaged = with_app1(&plain, b"Exif\0\0not a tiff header at all");
    let (world, _, outcomes) = restored(&damaged);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| !done.metadata_restored));
    assert_eq!(landed(&world), damaged);
}

#[test]
fn a_photo_that_already_has_exif_is_copied_byte_for_byte() {
    let original = with_exif(&jpeg(120, 90, 77), TAKEN);
    let (world, _, outcomes) = restored(&original);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| !done.metadata_restored));
    let landed = fs::read(world.library.path().join("2024/2024-03-15/C.jpg")).unwrap();
    assert_eq!(landed, original);
}

#[test]
fn a_restored_photo_still_counts_as_imported_on_the_next_scan() {
    let (world, roots, _) = restored(&jpeg(120, 90, 77));
    assert!(world.library.path().join(".original-sin/imported.tsv").exists());
    let again = run_quick(&roots);
    assert!(matches!(
        again.judgements[0].verdict,
        Verdict::Covered { tier: sin_core::Tier::Exact, .. }
    ));
}

#[test]
fn deleting_the_restored_copy_makes_the_takeout_photo_importable_again() {
    let (world, roots, _) = restored(&jpeg(120, 90, 77));
    fs::remove_file(world.library.path().join("2024/2024-03-09/C.jpg")).unwrap();
    assert_eq!(run_quick(&roots).judgements[0].verdict, Verdict::Import);
}

#[test]
fn deep_scans_agree_after_restoration() {
    let (_world, roots, _) = restored(&jpeg(120, 90, 77));
    let options = ScanOptions::new(Thoroughness::Deep);
    let found = scan(&roots, &options, &Cancel::default(), &quiet).unwrap();
    assert!(matches!(found.judgements[0].verdict, Verdict::Covered { .. }));
}

#[test]
fn a_jpeg_that_once_crashed_the_exif_writer_is_now_copied_safely() {
    const FOUND_BY_FUZZING: &[u8] = include_bytes!("fixtures/fuzz-found-jpeg.bin");
    let split = usize::from(u16::from_be_bytes([FOUND_BY_FUZZING[0], FOUND_BY_FUZZING[1]]));
    let (photo, json) = FOUND_BY_FUZZING[2..].split_at(split);
    let (_world, _, outcomes) = restored_with((photo, json));
    assert!(outcomes.iter().all(|o| o.result.is_ok()), "{outcomes:?}");
}
