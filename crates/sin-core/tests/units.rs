//! Media kinds, shapes and the richer rule.

use std::path::{Path, PathBuf};

use sin_core::{
    Camera, ContentHash, Dimensions, Facts, Fraction, Layout, LocalSecond, MediaKind, Place,
    UtcSecond, VisualHash,
};

fn photo(width: u32, height: u32, bytes: u64) -> Facts {
    Facts {
        bytes,
        shape: Dimensions::try_new(width, height),
        ..Facts::bare(PathBuf::from("a.jpg"), MediaKind::Photo, ContentHash::from_bytes([0; 32]))
    }
}

#[test]
fn extensions_pick_the_media_kind_whatever_their_case() {
    assert_eq!(MediaKind::from_extension("jpg"), Some(MediaKind::Photo));
    assert_eq!(MediaKind::from_extension("HEIC"), Some(MediaKind::Photo));
    assert_eq!(MediaKind::from_extension("Mp4"), Some(MediaKind::Video));
    for raw in ["pef", "SRW", "nrw", "srf", "sr2", "x3f"] {
        assert_eq!(MediaKind::from_extension(raw), Some(MediaKind::Photo), "{raw}");
    }
    for raw in ["a.CR3", "b/c.rwl", "d.orf"] {
        assert!(MediaKind::is_raw(Path::new(raw)), "{raw}");
        let extension = Path::new(raw).extension().and_then(|e| e.to_str()).expect("one");
        assert_eq!(MediaKind::from_extension(extension), Some(MediaKind::Photo), "{raw}");
    }
    assert!(!MediaKind::is_raw(Path::new("a.jpg")) && !MediaKind::is_raw(Path::new("nef")));
    for video in ["m2ts", "MPG", "mpeg"] {
        assert_eq!(MediaKind::from_extension(video), Some(MediaKind::Video), "{video}");
    }
    assert_eq!(MediaKind::from_extension("txt"), None);
    assert_eq!(MediaKind::from_extension(""), None);
}

#[test]
fn pixels_are_width_times_height() {
    assert_eq!(Dimensions::try_new(4000, 3000).expect("valid").pixels(), 12_000_000);
    assert!(Dimensions::try_new(0, 10).is_none());
}

#[test]
fn absurd_header_dimensions_neither_overflow_nor_wrap() {
    let huge = photo(3_000_000_000, 3_000_000_000, 100);
    let small = photo(1000, 1000, 100);
    assert!(huge.richer_than(&small));
    assert!(!small.richer_than(&huge));
    assert!(!huge.richer_than(&huge));
}

#[test]
fn richer_needs_a_quarter_more_pixels_or_twice_the_bytes_at_equal_size() {
    let original = photo(1000, 1000, 100);
    assert!(photo(1250, 1000, 100).richer_than(&original));
    assert!(!photo(1249, 1000, 100).richer_than(&original));
    assert!(photo(1000, 1000, 200).richer_than(&original));
    assert!(!photo(1000, 1000, 199).richer_than(&original));
    assert!(!photo(900, 1000, 900).richer_than(&original));
    assert!(!original.richer_than(&original));
}

#[test]
fn a_whole_photo_is_richer_than_one_cut_short_whatever_their_sizes() {
    let whole = photo(1000, 1000, 100);
    let cut = Facts { cut_short: true, ..photo(4000, 4000, 9000) };
    assert!(whole.richer_than(&cut));
    assert!(!cut.richer_than(&whole) && !cut.richer_than(&cut));
    assert!(!Facts { kind: MediaKind::Video, ..whole }.richer_than(&cut));
}

#[test]
fn a_motion_photos_clip_is_known_by_its_extension() {
    for clip in ["mp", "MP", "mp~2", "Mp~13"] {
        assert!(MediaKind::is_clip(clip));
        assert_eq!(MediaKind::from_extension(clip), Some(MediaKind::Video));
    }
    assert!(["mp4", "mp~", "mp~x", "mp2", "p"].iter().all(|other| !MediaKind::is_clip(other)));
}

#[test]
fn videos_and_unknown_sizes_are_never_richer() {
    let original = photo(1000, 1000, 100);
    let video = Facts { kind: MediaKind::Video, ..photo(4000, 4000, 9000) };
    assert!(!video.richer_than(&original));
    assert!(!Facts { shape: None, ..photo(1, 1, 9000) }.richer_than(&original));
}

#[test]
fn cameras_match_in_any_case_and_keep_their_own_spelling() {
    let camera = Camera::parse("  Pixel 7 ").expect("camera");
    assert_eq!((camera.name(), camera.as_str()), ("Pixel 7", "pixel 7"));
    assert_eq!(Some(&camera), Camera::parse("PIXEL 7").as_ref());
    assert!(camera.is_named("pixel 7") && camera.is_named("Pixel 7"));
    assert!(!camera.is_named("Pixel") && !camera.is_named("Pixel 7a"));
    assert!(Camera::parse("   ").is_none());
}

#[test]
fn a_sidecar_time_wins_over_the_modification_time() {
    let both = Facts {
        utc: Some(UtcSecond::from_unix(10)),
        modified: Some(UtcSecond::from_unix(20)),
        ..photo(1, 1, 1)
    };
    assert_eq!(both.stamp(), Some(UtcSecond::from_unix(10)));
    let only_modified = Facts { modified: Some(UtcSecond::from_unix(20)), ..photo(1, 1, 1) };
    assert_eq!(only_modified.stamp(), Some(UtcSecond::from_unix(20)));
    assert_eq!(photo(1, 1, 1).stamp(), None);
}

#[test]
fn a_time_has_its_year_unless_it_is_out_of_range() {
    let eve = sin_core::LocalSecond::parse_exif("2023:12:31 23:59:59").expect("time");
    assert_eq!(eve.year(), Some(2023));
    assert_eq!(sin_core::LocalSecond::from_unix(eve.unix() + 1).year(), Some(2024));
    assert_eq!(sin_core::LocalSecond::from_unix(i64::MAX).year(), None);
}

#[test]
fn undated_photos_are_filed_by_their_stamp() {
    let stamped = Facts { utc: UtcSecond::from_civil(2023, 7, 4, (12, 0, 0)), ..photo(1, 1, 1) };
    let date = stamped.calendar_date().expect("date");
    assert_eq!(Layout::YearDay.folder(Some(date)), PathBuf::from("2023").join("2023-07-04"));
    assert_eq!(Layout::YearDay.folder(photo(1, 1, 1).calendar_date()), PathBuf::from("Undated"));
}

#[test]
fn civil_times_convert_to_unix_seconds_and_back_to_exif_text() {
    let stamp = UtcSecond::from_civil(2024, 3, 15, (10, 20, 30)).expect("valid");
    assert_eq!(stamp.unix(), 1_710_498_030);
    assert_eq!(stamp.exif_text().as_deref(), Some("2024:03:15 10:20:30"));
    assert!(UtcSecond::from_civil(2024, 13, 1, (0, 0, 0)).is_none());
    assert!(UtcSecond::from_civil(2024, 2, 30, (0, 0, 0)).is_none());
    assert!(UtcSecond::from_civil(2024, 2, 2, (24, 0, 0)).is_none());
}

#[test]
fn fractions_of_a_second_are_read_as_digits_after_the_point() {
    let read = |text| Fraction::parse_exif(text).map(Fraction::thousandths);
    assert_eq!(["5", "05", "123", "123456", "00 \0"].map(read), [500, 50, 123, 123, 0].map(Some));
    assert_eq!(["", " ", "-5", "1.2", "half"].map(read), [None; 5]);
    let [some, other] = [1, 2].map(|part| Some(Fraction::from_thousandths(part)));
    assert!(Fraction::is_compatible(some, some) && Fraction::is_compatible(some, None));
    assert!(!Fraction::is_compatible(some, other));
}

#[test]
fn local_times_show_as_dates() {
    let moment = LocalSecond::parse_exif("2024:03:15 10:20:30").expect("valid");
    assert_eq!(moment.to_string(), "2024-03-15 10:20:30");
    assert_eq!(LocalSecond::from_unix(moment.unix()), moment);
}

#[test]
fn visual_hashes_expose_their_bits_and_distance() {
    let (a, b) = (VisualHash::from_bits(0b1011), VisualHash::from_bits(0b0001));
    assert_eq!((a.bits(), a.distance(b)), (0b1011, 2));
    assert!(a.looks_like(b));
    assert!(!VisualHash::from_bits(0).looks_like(VisualHash::from_bits(0x7F)));
    assert!(VisualHash::from_bits(0).looks_like(VisualHash::from_bits(0x3F)));
}

#[test]
fn places_are_checked_at_every_edge() {
    assert!(Place::try_new(48.8584, 2.2945, Some(35.0)).is_some());
    assert!(Place::try_new(0.0, 0.0, None).is_none());
    assert!(Place::try_new(0.0, 1.0, None).is_some());
    assert!(Place::try_new(1.0, 0.0, None).is_some());
    assert!(Place::try_new(90.0, 180.0, None).is_some());
    assert!(Place::try_new(-90.0, -180.0, None).is_some());
    assert!(Place::try_new(90.0001, 0.0, None).is_none());
    assert!(Place::try_new(0.0, 180.0001, None).is_none());
    assert!(Place::try_new(f64::NAN, 1.0, None).is_none());
    assert!(Place::try_new(1.0, f64::INFINITY, None).is_none());
}

#[test]
fn altitudes_outside_the_earth_are_dropped_but_the_place_stays() {
    let high = Place::try_new(10.0, 10.0, Some(25_000.0)).expect("place");
    assert_eq!(high.altitude(), None);
    assert_eq!(Place::try_new(10.0, 10.0, Some(20_000.0)).expect("place").altitude(), None);
    let deep = Place::try_new(10.0, 10.0, Some(-19_999.0)).expect("place");
    assert!(deep.altitude().is_some_and(|a| (a + 19_999.0).abs() < 0.01));
    assert_eq!(Place::try_new(10.0, 10.0, None).expect("place").altitude(), None);
}

#[test]
fn hashes_parse_from_hex_and_refuse_anything_else() {
    let hash = ContentHash::from_bytes(std::array::from_fn(|i| u8::try_from(i * 7).expect("byte")));
    assert_eq!(ContentHash::parse_hex(&hash.to_string()), Some(hash));
    assert_eq!(ContentHash::parse_hex(&format!(" {hash}\n")), Some(hash));
    assert_eq!(ContentHash::parse_hex(&"g".repeat(64)), None);
    assert_eq!(ContentHash::parse_hex(&"0".repeat(63)), None);
    assert_eq!(ContentHash::parse_hex(&"0".repeat(66)), None);
    assert_eq!(ContentHash::parse_hex(&"ff".repeat(32)), Some(ContentHash::from_bytes([255; 32])));
}
