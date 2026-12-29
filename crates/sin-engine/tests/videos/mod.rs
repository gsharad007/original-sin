//! What videos say of themselves, read for browsing.

use tempfile::TempDir;

use super::indexed;
use super::support::{TAKEN, android_video, boxed, jpeg, put, with_offset};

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
    let world = super::support::world();
    let taken = 1_562_241_600;
    put(world.takeout.path(), "Photos from 2019/bare.mp4", &android_video(taken));
    put(world.takeout.path(), "Photos from 2019/told.mp4", &android_video(taken + 1));
    let told = super::support::sidecar(taken + 500, "");
    put(world.takeout.path(), "Photos from 2019/told.mp4.json", told.as_bytes());
    let found = super::support::run_quick(&super::support::roots(
        world.library.path(),
        world.takeout.path(),
    ));
    let given: Vec<_> =
        found.takeout.iter().map(|f| f.taken_utc().map(sin_core::UtcSecond::unix)).collect();
    assert_eq!(given, [Some(taken), Some(taken + 500)]);
}

/// A Live Photo whose halves are named apart: the HEIC is the library's
/// own small test picture given, by `ExifTool`, an Apple maker note holding
/// a content identifier; the video carries the same one.
#[test]
fn a_live_photos_halves_carry_one_identifier_through_the_index_and_its_cache() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "IMG_0001.HEIC", include_bytes!("../fixtures/live.heic"));
    put(library.path(), "IMG_0001 (2).MOV", &iphone_video());
    for _ in 0..2 {
        let found = indexed(library.path(), Some(cache.path()));
        let ids: Vec<_> = found.facts.iter().map(|facts| facts.live).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids[0].is_some() && ids[0] == ids[1], "{ids:?}");
    }
}
