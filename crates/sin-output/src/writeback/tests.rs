use std::time::{Duration, SystemTime};

use image::{DynamicImage, RgbImage};
use sin_catalog::{Develop, Rating, Rotation, Tag};

use super::*;
use crate::export::{Format, encode};

pub(super) fn picture(format: Format) -> Vec<u8> {
    let pixels = RgbImage::from_fn(16, 12, |x, y| image::Rgb([level(x, 9), level(y, 13), 77]));
    encode(&DynamicImage::ImageRgb8(pixels), format).expect("encoded")
}

fn level(at: u32, step: u32) -> u8 {
    u8::try_from(at * step).unwrap_or(u8::MAX)
}

pub(super) fn starred() -> Meta {
    Meta {
        rating: Rating::new(4).expect("stars"),
        tags: [Tag::parse("beach").expect("tag")].into(),
        caption: Some("Low tide".into()),
        ..Meta::default()
    }
}

/// What the picture's packet says, read as a sidecar would be.
pub(super) fn said(bytes: &[u8]) -> Meta {
    xmp::embedded(bytes).map(xmp::read).expect("a packet")
}

pub(super) fn pixels(bytes: &[u8]) -> Vec<u8> {
    image::load_from_memory(bytes).expect("a picture").to_rgb8().into_raw()
}

/// A JPEG with an Exif segment after its JFIF one.
/// What a photo becomes as its caption grows: written first where its
/// packet was, then at the end with the old packet blanked.
pub(super) fn grown(photo: &[u8]) -> Vec<u8> {
    let captioned = |words| Meta { caption: Some(vec!["tide"; words].join(" ")), ..starred() };
    let written = rewrite(photo, &starred()).expect("written").expect("changed");
    let longer = rewrite(&written, &captioned(100)).expect("written").expect("changed");
    assert_eq!(longer.len(), written.len(), "written where it was");
    assert_eq!(said(&longer).caption.map(|c| c.len()), Some(499));
    let longest = rewrite(&longer, &captioned(1000)).expect("written").expect("changed");
    assert!(longest.len() > longer.len(), "moved to the end");
    assert_eq!(said(&longest).caption.map(|c| c.len()), Some(4999));
    let packets = longest.windows(10).filter(|window| window == b"<x:xmpmeta").count();
    assert_eq!(packets, 1, "the old one blanked");
    longest
}

fn with_exif(jpeg: &[u8]) -> Vec<u8> {
    let (found, _) = segments(jpeg).expect("segments");
    let after = found.iter().take_while(|s| s.marker == APP0).last().map_or(2, |s| s.end);
    let exif = [&[0xFF, APP1, 0, 10][..], b"Exif\0\0", &[1, 2]].concat();
    [&jpeg[..after], &exif, &jpeg[after..]].concat()
}

#[test]
fn a_jpeg_takes_the_details_after_its_exif_and_keeps_its_picture() {
    let jpeg = with_exif(&picture(Format::Jpeg { quality: 90 }));
    let written = rewrite(&jpeg, &starred()).expect("written").expect("changed");
    assert_eq!(said(&written).rating, starred().rating);
    assert_eq!(said(&written).caption.as_deref(), Some("Low tide"));
    assert_eq!(pixels(&written), pixels(&jpeg));
    let (found, _) = segments(&written).expect("segments");
    let markers: Vec<bool> = found.iter().map(|&s| is_xmp(&written, s)).collect();
    let exif_at = found.iter().position(|s| written[s.start + 4..].starts_with(b"Exif"));
    assert_eq!(markers.iter().position(|&xmp| xmp), exif_at.map(|at| at + 1), "{markers:?}");
    assert_eq!(rewrite(&written, &starred()), Ok(None), "nothing new to say");
}

#[test]
fn a_packet_already_there_is_rewritten_in_place_keeping_what_others_wrote() {
    let packet = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:GPano=\"http://ns.google.com/photos/1.0/panorama/\" xmp:Rating=\"1\" GPano:ProjectionType=\"equirectangular\"/></rdf:RDF></x:xmpmeta>";
    let jpeg = crate::embed::embed(picture(Format::Jpeg { quality: 90 }), Some(packet));
    let written = rewrite(&jpeg, &starred()).expect("written").expect("changed");
    let text = xmp::embedded(&written).expect("packet");
    assert!(text.contains("equirectangular"), "{text}");
    assert_eq!(said(&written).rating, starred().rating);
    let (found, _) = segments(&written).expect("segments");
    assert_eq!(found.iter().filter(|&&s| is_xmp(&written, s)).count(), 1, "one packet");
    assert_eq!(pixels(&written), pixels(&jpeg));
}

#[test]
fn edits_and_turns_stay_out_of_the_file() {
    let meta = Meta {
        rotation: Rotation::quarter_turns(1),
        develop: Develop { straighten: 5, ..Develop::default() },
        ..starred()
    };
    let written =
        rewrite(&picture(Format::Png), &shared(&meta)).expect("written").expect("changed");
    let back = said(&written);
    assert_eq!((back.rotation, back.develop), (Rotation::default(), Develop::default()));
    assert_eq!(back.tags, starred().tags);
}

#[test]
fn a_png_takes_the_details_and_keeps_every_other_chunk() {
    let png = picture(Format::Png);
    let written = rewrite(&png, &starred()).expect("written").expect("changed");
    assert_eq!(said(&written).caption.as_deref(), Some("Low tide"));
    assert_eq!(pixels(&written), pixels(&png));
    let again = Meta { caption: Some("High tide".into()), ..starred() };
    let rewritten = rewrite(&written, &again).expect("written").expect("changed");
    assert_eq!(said(&rewritten).caption.as_deref(), Some("High tide"));
    let packets = chunks(&rewritten).expect("chunks");
    assert_eq!(packets.iter().filter(|&&c| is_xmp_chunk(&rewritten, c)).count(), 1);
    assert_eq!(rewrite(&rewritten, &again), Ok(None));
}

/// A PNG whose XMP chunk is marked compressed.
fn compressed_png() -> Vec<u8> {
    let png = picture(Format::Png);
    let written = rewrite(&png, &starred()).expect("written").expect("changed");
    let found = chunks(&written).expect("chunks");
    let packet = found.iter().copied().find(|&c| is_xmp_chunk(&written, c)).expect("packet");
    let mut broken = written;
    broken[packet.start + 8 + PNG_XMP.len()] = 1;
    let crc = crc32(&broken[packet.start + 4..packet.end - 4]);
    broken[packet.end - 4..packet.end].copy_from_slice(&crc.to_be_bytes());
    broken
}

#[test]
fn files_this_app_cannot_safely_rewrite_are_left_alone() {
    let meta = starred();
    assert_eq!(rewrite(b"GIF89a", &meta), Ok(None), "a kind that holds no packet");
    assert!(rewrite(&[0xFF, 0xD8, 0xFF, 0xE1, 0, 1], &meta).is_err(), "a cut-off JPEG");
    assert!(rewrite(&[0xFF, 0xD8, 0xFF, 0xD9], &meta).is_err(), "no picture");
    let mut png = picture(Format::Png);
    let last = png.len() - 1;
    png[last] ^= 1;
    assert!(rewrite(&png, &meta).is_err(), "a broken check");
    assert!(rewrite(&compressed_png(), &meta).is_err_and(|why| why.contains("compressed")));
    let huge = Meta { caption: Some("x".repeat(70_000)), ..meta };
    let jpeg = picture(Format::Jpeg { quality: 90 });
    assert!(rewrite(&jpeg, &huge).is_err_and(|why| why.contains("too much")));
    let not_text =
        [&jpeg[..2], &[0xFF, APP1, 0, 33][..], JPEG_XMP, &[0xC3, 0x28], &jpeg[2..]].concat();
    assert!(rewrite(&not_text, &starred()).is_err_and(|why| why.contains("not text")));
}

#[test]
fn writing_into_a_photo_keeps_its_time_and_its_first_hash() {
    let (root, scans) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("scans"));
    let path = root.path().join("a.jpg");
    let jpeg = picture(Format::Jpeg { quality: 90 });
    fs::write(&path, &jpeg).expect("photo");
    let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    File::options().write(true).open(&path).expect("open").set_modified(then).expect("time");
    let first = hash_of(&jpeg);
    let wrote =
        write_into(root.path(), Path::new("a.jpg"), &starred(), (first, Some(scans.path())));
    assert_eq!(wrote, Ok(true));
    let now = fs::read(&path).expect("read");
    assert_eq!(said(&now).rating, starred().rating);
    assert_eq!(fs::metadata(&path).and_then(|m| m.modified()).ok(), Some(then));
    assert_eq!(Rewritten::load(scans.path()).first(hash_of(&now)), first);
    let again = write_into(root.path(), Path::new("a.jpg"), &starred(), (first, None));
    assert_eq!(again, Ok(false), "already says so");
    assert!(fs::read_dir(root.path()).expect("list").count() == 1, "no partial file left");
}

#[test]
fn photos_that_cannot_be_written_say_why() {
    let root = tempfile::tempdir().expect("root");
    let first = ContentHash::from_bytes([0; 32]);
    let gone = write_into(root.path(), Path::new("gone.jpg"), &starred(), (first, None));
    assert!(gone.is_err_and(|why| why.starts_with("gone.jpg")));
    fs::write(root.path().join("a.cr2"), picture(Format::Tiff)).expect("photo");
    let raw = write_into(root.path(), Path::new("a.cr2"), &starred(), (first, None));
    assert!(raw.is_err_and(|why| why.contains("not written into this kind")), "raw files");
    fs::write(root.path().join("a.webp"), picture(Format::WebP)).expect("photo");
    assert_eq!(write_into(root.path(), Path::new("a.webp"), &starred(), (first, None)), Ok(true));
    let locked = root.path().join("locked.jpg");
    fs::write(&locked, picture(Format::Jpeg { quality: 90 })).expect("photo");
    let mut permissions = fs::metadata(&locked).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions).expect("read-only");
    let refused = write_into(root.path(), Path::new("locked.jpg"), &starred(), (first, None));
    assert!(refused.is_err_and(|why| why.contains("read-only")));
}

#[test]
fn the_library_still_knows_a_rewritten_photo_by_its_first_hash() {
    let (root, cache) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
    let jpeg = picture(Format::Jpeg { quality: 90 });
    fs::write(root.path().join("a.jpg"), &jpeg).expect("photo");
    let open = || {
        sin_library::open(root.path(), Some(cache.path()), &sin_engine::Cancel::default(), &|_| {})
    };
    let first = open().expect("opened").catalog.entries()[0].facts.content;
    assert_eq!(first, hash_of(&jpeg));
    let scans = cache.path().join("scans");
    let wrote = write_into(root.path(), Path::new("a.jpg"), &starred(), (first, Some(&scans)));
    assert_eq!(wrote, Ok(true));
    let opened = open().expect("opened again");
    assert_eq!(opened.catalog.entries()[0].facts.content, first);
}

/// Files of every kind written into, cut short or with bytes changed: the
/// writer never panics, and a file it wrote already says what it was told.
mod broken {
    use proptest::prelude::*;

    use super::*;

    fn whole(kind: usize) -> Vec<u8> {
        match kind {
            0 => picture(Format::WebP),
            1 => picture(Format::Tiff),
            2 => include_bytes!("../../../sin-imaging/tests/fixtures/turned.heic").to_vec(),
            3 => include_bytes!("../../../sin-avif/tests/fixtures/alpha.avif").to_vec(),
            4 => picture(Format::Png),
            _ => picture(Format::Jpeg { quality: 80 }),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]
        #[test]
        fn broken_files_never_panic_and_written_ones_say_so(
            kind in 0..6_usize,
            written_first in any::<bool>(),
            cut in any::<prop::sample::Index>(),
            changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6),
        ) {
            let mut bytes = whole(kind);
            if written_first {
                bytes = rewrite(&bytes, &starred()).ok().flatten().unwrap_or(bytes);
            }
            for (at, byte) in changes {
                let at = at.index(bytes.len());
                bytes[at] = byte;
            }
            bytes.truncate(cut.index(bytes.len() + 1).max(4));
            let told = Meta { caption: Some("Changed".into()), ..starred() };
            if let Ok(Some(out)) = rewrite(&bytes, &told) {
                prop_assert_eq!(rewrite(&out, &told), Ok(None));
            }
        }
    }
}
