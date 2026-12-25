//! Reading one library folder on its own, for browsing.
#![expect(clippy::unwrap_used, reason = "a test stops at the first broken expectation")]

use std::path::{Path, PathBuf};

use image::DynamicImage;
use sin_engine::{Cancel, held_now, index, visual_hash_of};
use tempfile::TempDir;

mod support;
use support::{TAKEN, gradient, jpeg, put, quiet, with_exif, with_gps, with_offset, zip_of};

fn indexed(root: &Path, cache: Option<&Path>) -> sin_engine::Index {
    index(root, cache, &Cancel::default(), &quiet).unwrap()
}

#[test]
fn a_library_index_reads_time_camera_place_and_file_dates() {
    let library = TempDir::new().unwrap();
    put(library.path(), "2024/a.jpg", &with_exif(&jpeg(16, 8, 10), TAKEN));
    put(library.path(), "2024/b.jpg", &with_gps(&jpeg(16, 8, 20)));
    let found = indexed(library.path(), None);
    assert_eq!(found.facts.len(), 2);
    let a = found.facts.iter().find(|f| f.path.ends_with("a.jpg")).unwrap();
    assert!(a.local.is_some() && a.camera.is_some() && a.modified.is_some());
    let b = found.facts.iter().find(|f| f.path.ends_with("b.jpg")).unwrap();
    let place = b.place.expect("place");
    assert!((place.latitude() - 51.5).abs() < 1e-6);
    assert!((place.longitude() + 0.125).abs() < 1e-6);
    assert_eq!(place.altitude(), Some(-35.0));
}

#[test]
fn places_survive_the_cache() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "b.jpg", &with_gps(&jpeg(16, 8, 20)));
    let first = indexed(library.path(), Some(cache.path()));
    let second = indexed(library.path(), Some(cache.path()));
    assert_eq!(first.facts[0].place, second.facts[0].place);
    assert!(second.facts[0].place.is_some() && second.facts[0].modified.is_some());
}

#[test]
fn what_a_few_photos_hold_now_is_read_without_the_rest() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    for (name, shade) in [("a.jpg", 10), ("trip/b.jpg", 20), ("c.jpg", 30)] {
        put(library.path(), name, &jpeg(16, 8, shade));
    }
    let before = indexed(library.path(), Some(cache.path())).facts;
    put(library.path(), "trip/b.jpg", &jpeg(24, 8, 90));
    let asked = ["a.jpg", "trip/b.jpg", "gone.jpg"].map(PathBuf::from);
    let now = held_now(library.path(), cache.path(), &asked);
    let paths: Vec<_> = now.iter().map(|fact| &fact.path).collect();
    assert_eq!(paths, [&asked[0], &asked[1]]);
    let was = |path| before.iter().find(|fact| &fact.path == path).unwrap().content;
    assert!(now[0].content == was(&asked[0]) && now[1].content != was(&asked[1]));
}

#[test]
fn zips_and_hidden_folders_in_a_library_are_not_browsed() {
    let library = TempDir::new().unwrap();
    put(library.path(), "loose.jpg", &jpeg(8, 8, 1));
    zip_of(&library.path().join("old.zip"), &[("inside.jpg", &jpeg(8, 8, 2))]);
    put(library.path(), ".picasaoriginals/loose.jpg", &jpeg(8, 8, 3));
    put(library.path(), "a/@eaDir/thumb.jpg", &jpeg(8, 8, 4));
    let found = indexed(library.path(), None);
    let names: Vec<_> = found.facts.iter().map(|f| f.path.clone()).collect();
    assert_eq!(names, [Path::new("loose.jpg")]);
}

#[test]
fn a_cancelled_index_stops() {
    let library = TempDir::new().unwrap();
    put(library.path(), "a.jpg", &jpeg(8, 8, 1));
    let cancel = Cancel::default();
    cancel.request();
    assert!(index(library.path(), None, &cancel, &quiet).is_err());
}

#[test]
fn the_public_visual_hash_matches_a_resized_copy() {
    let big = DynamicImage::ImageRgb8(gradient(320, 240));
    let small = big.thumbnail(80, 60);
    assert!(visual_hash_of(&big).looks_like(visual_hash_of(&small)));
}

fn boxed(kind: &[u8], body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len() + 8).unwrap();
    [&size.to_be_bytes()[..], kind, body].concat()
}

/// A MOV file as an iPhone lays it out: the pictures, then the `moov` box
/// with Apple's keys for when, where and on what.
fn iphone_video() -> Vec<u8> {
    let pairs = [
        ("com.apple.quicktime.creationdate", "2023-05-14T10:20:30-0700"),
        ("com.apple.quicktime.location.ISO6709", "+37.7858-122.4064/"),
        ("com.apple.quicktime.model", "iPhone 14 Pro"),
        ("com.apple.quicktime.content.identifier", "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F"),
    ];
    let count = u32::try_from(pairs.len()).unwrap().to_be_bytes();
    let names: Vec<u8> = pairs.iter().flat_map(|(n, _)| boxed(b"mdta", n.as_bytes())).collect();
    let items: Vec<u8> = (1u32..)
        .zip(&pairs)
        .flat_map(|(index, (_, value))| {
            let data = [&[0, 0, 0, 1, 0, 0, 0, 0][..], value.as_bytes()].concat();
            boxed(&index.to_be_bytes(), &boxed(b"data", &data))
        })
        .collect();
    let keys = boxed(b"keys", &[&[0u8; 4][..], &count, &names].concat());
    let meta = boxed(b"meta", &[keys, boxed(b"ilst", &items)].concat());
    let ftyp = boxed(b"ftyp", b"qt  \0\0\0\0qt  ");
    [ftyp, boxed(b"mdat", &vec![7u8; 300_000]), boxed(b"moov", &meta)].concat()
}

#[test]
fn a_video_gives_its_own_time_place_and_camera_and_keeps_them_in_the_cache() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "IMG_0001.MOV", &iphone_video());
    for _ in 0..2 {
        let found = indexed(library.path(), Some(cache.path()));
        let video = &found.facts[0];
        let shown = video.local.map(|local| local.to_string());
        assert_eq!(shown.as_deref(), Some("2023-05-14 10:20:30"));
        assert_eq!(video.utc.map(sin_core::UtcSecond::unix), Some(1_684_084_830));
        let place = video.place.expect("place");
        assert!((place.latitude() - 37.7858).abs() < 1e-6, "{}", place.latitude());
        assert_eq!(video.camera.as_ref().map(sin_core::Camera::as_str), Some("iphone 14 pro"));
        let live = video.live.map(|id| id.to_string());
        assert_eq!(live.as_deref(), Some("8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F"));
    }
}

/// An MP4 file as Android phones write one: universal time in `mvhd` and
/// the phone's model, nothing of its clock.
fn android_video(unix: i64) -> Vec<u8> {
    let made = u32::try_from(unix + 2_082_844_800).unwrap().to_be_bytes();
    let mvhd = boxed(b"mvhd", &[&[0u8; 4][..], &made, &made, &[0, 0, 3, 232, 0, 0, 0, 9]].concat());
    let model = boxed(b"\xa9mod", &[&[0, 7, 0x15, 0xc7][..], b"Pixel 8"].concat());
    let ftyp = boxed(b"ftyp", b"isom\0\0\x02\0");
    [ftyp, boxed(b"moov", &[mvhd, boxed(b"udta", &model)].concat())].concat()
}

#[test]
fn a_video_giving_only_universal_time_is_put_on_the_clock_of_the_photos_beside_it() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "PXL_1.jpg", &with_offset(&jpeg(16, 8, 10), TAKEN, "+09:00"));
    let tokyo = sin_core::LocalSecond::parse_exif(TAKEN).unwrap().unix() - 9 * 3600;
    put(library.path(), "PXL_2.mp4", &android_video(tokyo + 600));
    for _ in 0..2 {
        let found = indexed(library.path(), Some(cache.path()));
        let video = found.facts.iter().find(|f| f.path.ends_with("PXL_2.mp4")).expect("video");
        let shown = video.local.map(|local| local.to_string());
        assert_eq!(shown.as_deref(), Some("2024-03-15 10:30:30"), "ten minutes after the photo");
        assert!(video.clock_guessed);
    }
}

#[test]
fn a_takeout_video_without_a_sidecar_keeps_the_time_it_gives_itself() {
    let world = support::world();
    let taken = 1_562_241_600;
    put(world.takeout.path(), "Photos from 2019/bare.mp4", &android_video(taken));
    put(world.takeout.path(), "Photos from 2019/told.mp4", &android_video(taken + 1));
    let told = support::sidecar(taken + 500, "");
    put(world.takeout.path(), "Photos from 2019/told.mp4.json", told.as_bytes());
    let found = support::run_quick(&support::roots(world.library.path(), world.takeout.path()));
    let given: Vec<_> =
        found.takeout.iter().map(|f| f.utc.map(sin_core::UtcSecond::unix)).collect();
    assert_eq!(given, [Some(taken), Some(taken + 500)]);
}

/// A Live Photo whose halves are named apart: the HEIC is the library's
/// own small test picture given, by `ExifTool`, an Apple maker note holding
/// a content identifier; the video carries the same one.
#[test]
fn a_live_photos_halves_carry_one_identifier_through_the_index_and_its_cache() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "IMG_0001.HEIC", include_bytes!("fixtures/live.heic"));
    put(library.path(), "IMG_0001 (2).MOV", &iphone_video());
    for _ in 0..2 {
        let found = indexed(library.path(), Some(cache.path()));
        let ids: Vec<_> = found.facts.iter().map(|facts| facts.live).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids[0].is_some() && ids[0] == ids[1], "{ids:?}");
    }
}
