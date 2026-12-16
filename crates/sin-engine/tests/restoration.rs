//! Writing the details from a sidecar back into a copied photo.
#![allow(clippy::indexing_slicing, reason = "a test stops at the first broken expectation")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first broken expectation"
)]

use std::fs;
use std::io::Cursor;

use exif::{In, Tag, Value};
use image::ImageReader;
use sin_core::Verdict;
use sin_engine::{Cancel, ScanOptions, Thoroughness, absolve, scan};
use tempfile::TempDir;

mod support;
use support::{
    TAKEN, jobs_of, jpeg, put, quiet, roots, run_quick, sidecar, with_empty_exif, with_exif,
};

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

struct World {
    library: TempDir,
    takeout: TempDir,
}

fn world(media: &[u8]) -> World {
    let world = World { library: TempDir::new().unwrap(), takeout: TempDir::new().unwrap() };
    put(world.takeout.path(), "Takeout/Photos from 2024/C.jpg", media);
    put(
        world.takeout.path(),
        "Takeout/Photos from 2024/C.jpg.supplemental-metadata.json",
        sidecar(1_710_000_000, GEO).as_bytes(),
    );
    world
}

fn landed(world: &World) -> Vec<u8> {
    fs::read(world.library.path().join("2024/2024-03-09/C.jpg")).unwrap()
}

#[test]
fn a_photo_stripped_of_metadata_gets_its_time_place_and_caption_back() {
    let plain = jpeg(120, 90, 77);
    let world = world(&plain);
    let roots = roots(world.library.path(), world.takeout.path());
    let outcomes = absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet);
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
    let world = world(&hollow);
    let roots = roots(world.library.path(), world.takeout.path());
    let outcomes = absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| done.metadata_restored));
    let exif = exif_of(&landed(&world));
    assert_eq!(text(&exif, Tag::DateTimeOriginal), "2024:03:09 16:00:00");
}

#[test]
fn an_unreadable_exif_block_is_never_thrown_away() {
    let plain = jpeg(120, 90, 77);
    let payload = b"Exif\0\0not a tiff header at all";
    let length = u16::try_from(payload.len() + 2).unwrap();
    let damaged =
        [&plain[..2], &[0xFF, 0xE1], &length.to_be_bytes(), payload.as_slice(), &plain[2..]]
            .concat();
    let world = world(&damaged);
    let roots = roots(world.library.path(), world.takeout.path());
    let outcomes = absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| !done.metadata_restored));
    assert_eq!(landed(&world), damaged);
}

#[test]
fn a_photo_that_already_has_exif_is_copied_byte_for_byte() {
    let original = with_exif(&jpeg(120, 90, 77), TAKEN);
    let world = world(&original);
    let roots = roots(world.library.path(), world.takeout.path());
    let outcomes = absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet);
    assert!(outcomes[0].result.as_ref().is_ok_and(|done| !done.metadata_restored));
    let landed = fs::read(world.library.path().join("2024/2024-03-15/C.jpg")).unwrap();
    assert_eq!(landed, original);
}

#[test]
fn a_restored_photo_still_counts_as_imported_on_the_next_scan() {
    let world = world(&jpeg(120, 90, 77));
    let roots = roots(world.library.path(), world.takeout.path());
    drop(absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet));
    assert!(world.library.path().join(".original-sin/imported.tsv").exists());
    let again = run_quick(&roots);
    assert!(matches!(
        again.judgements[0].verdict,
        Verdict::Covered { tier: sin_core::Tier::Exact, .. }
    ));
}

#[test]
fn deleting_the_restored_copy_makes_the_takeout_photo_importable_again() {
    let world = world(&jpeg(120, 90, 77));
    let roots = roots(world.library.path(), world.takeout.path());
    drop(absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet));
    fs::remove_file(world.library.path().join("2024/2024-03-09/C.jpg")).unwrap();
    assert_eq!(run_quick(&roots).judgements[0].verdict, Verdict::Import);
}

#[test]
fn deep_scans_agree_after_restoration() {
    let world = world(&jpeg(120, 90, 77));
    let roots = roots(world.library.path(), world.takeout.path());
    drop(absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet));
    let options = ScanOptions::new(Thoroughness::Deep);
    let found = scan(&roots, &options, &Cancel::default(), &quiet).unwrap();
    assert!(matches!(found.judgements[0].verdict, Verdict::Covered { .. }));
}

#[test]
fn a_jpeg_that_once_crashed_the_exif_writer_is_now_copied_safely() {
    const FOUND_BY_FUZZING: &[u8] = include_bytes!("fixtures/fuzz-found-jpeg.bin");
    let split = usize::from(u16::from_be_bytes([FOUND_BY_FUZZING[0], FOUND_BY_FUZZING[1]]));
    let (photo, json) = FOUND_BY_FUZZING[2..].split_at(split);
    let world = world(photo);
    put(world.takeout.path(), "Takeout/Photos from 2024/C.jpg.supplemental-metadata.json", json);
    let roots = roots(world.library.path(), world.takeout.path());
    let outcomes = absolve(&roots, &jobs_of(run_quick(&roots)), &Cancel::default(), &quiet);
    assert!(outcomes.iter().all(|o| o.result.is_ok()), "{outcomes:?}");
}
