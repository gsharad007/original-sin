use std::path::Path;

use image::{DynamicImage, RgbImage, RgbaImage};
use sin_catalog::develop::Crop;
use sin_catalog::{Develop, Meta, Original, Rotation};

use super::*;
use crate::export::{Effort, Format, encode};

mod layout;

const KINDS: [Format; 5] = [
    Format::Jpeg { quality: 90 },
    Format::Png,
    Format::WebP,
    Format::Tiff,
    Format::Avif { quality: 80 },
];

fn picture(format: Format) -> Vec<u8> {
    let pixels = RgbImage::from_fn(16, 12, |x, y| image::Rgb([level(x, 9), level(y, 13), 77]));
    encode(&DynamicImage::ImageRgb8(pixels), format, Effort::Quick).expect("encoded")
}

fn level(at: u32, step: u32) -> u8 {
    u8::try_from(at * step).unwrap_or(u8::MAX)
}

/// A packet with this caption.
fn captioned(caption: &str) -> String {
    xmp::write(None, &Meta { caption: Some(caption.to_owned()), ..Meta::default() })
}

/// Something made from this many photos, each turned and cropped.
fn made_from(photos: u16) -> Making {
    let develop = Develop { crop: Crop::new(0.1, 0.2, 0.7, 0.9), ..Develop::default() };
    let original = |n: u16| {
        let content = sin_engine::hash_of(&n.to_be_bytes());
        let edits = (Rotation::quarter_turns(n.to_be_bytes()[1] % 4), develop.clone());
        Original::new(Path::new(&format!("trip/{n}.jpg")), content, edits)
    };
    Making::new("copy", (0..photos).map(original).collect()).with("Quality", &90)
}

fn shown(bytes: &[u8]) -> DynamicImage {
    sin_imaging::picture::decode(bytes, Path::new("a.bin")).expect("a picture")
}

fn caption(bytes: &[u8]) -> Option<String> {
    xmp::embedded(bytes).and_then(|packet| xmp::read(packet).caption)
}

#[test]
fn every_kind_of_copy_says_how_it_was_made_and_shows_the_same() {
    for (format, words) in KINDS.into_iter().flat_map(|kind| [(kind, "Low"), (kind, "High")]) {
        let plain = picture(format);
        let made = embed(&plain, Some(&captioned(words)), &made_from(2)).expect("embedded");
        assert_eq!(xmp::making_in(&made), Some(made_from(2)), "{format:?}");
        assert_eq!(caption(&made).as_deref(), Some(words), "{format:?}");
        assert_eq!(shown(&made), shown(&plain), "{format:?}");
    }
}

#[test]
fn see_through_parts_are_kept() {
    let clear = RgbaImage::from_fn(9, 7, |x, y| image::Rgba([level(x, 20), level(y, 20), 5, 99]));
    let webp =
        encode(&DynamicImage::ImageRgba8(clear), Format::WebP, Effort::Quick).expect("encoded");
    let avif = include_bytes!("../../../sin-avif/tests/fixtures/alpha.avif");
    for plain in [&webp[..], avif] {
        let made = embed(plain, None, &made_from(1)).expect("embedded");
        assert!(shown(&made).color().has_alpha());
        assert_eq!(shown(&made), shown(plain));
        assert_eq!(xmp::making_in(&made), Some(made_from(1)));
    }
}

#[test]
fn a_record_too_long_for_one_part_of_a_jpeg_goes_in_several() {
    let plain = picture(Format::Jpeg { quality: 90 });
    let made = embed(&plain, Some(&captioned("Tide")), &made_from(700)).expect("embedded");
    let parts = made.windows(xmp::PART.len()).filter(|&window| window == xmp::PART).count();
    assert_eq!(parts, 2, "{} bytes", made.len() - plain.len());
    assert_eq!(xmp::making_in(&made), Some(made_from(700)));
    assert_eq!(caption(&made).as_deref(), Some("Tide"), "for other programs, in the first part");
    assert_eq!(shown(&made), shown(&plain));
    let cut = [&made[..made.len() / 2], &plain].concat();
    assert_eq!(xmp::making_in(&cut), None, "only the whole of it is read");
}

#[test]
fn a_caption_too_long_for_a_jpeg_does_not_keep_the_record_out() {
    let words = captioned(&"tide ".repeat(20_000));
    let made = embed(&picture(Format::Jpeg { quality: 90 }), Some(&words), &made_from(1));
    let made = made.expect("embedded");
    assert_eq!(xmp::making_in(&made), Some(made_from(1)));
    assert!(image::load_from_memory(&made).is_ok());
}

#[test]
fn what_cannot_hold_a_record_is_refused() {
    for odd in [&b"GIF89a"[..], b"II*\0", b"RIFF\0\0\0\0WEBPVP8 ", PNG_SIGNATURE, &[0xFF, 0xD8]] {
        assert_eq!(
            embed(odd, None, &made_from(1)).is_err(),
            !odd.starts_with(&[0xFF, 0xD8]),
            "{odd:?}"
        );
    }
}

/// Pictures of every kind cut short or with bytes changed.
mod broken {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]
        #[test]
        fn broken_files_never_panic(
            kind in 0..KINDS.len(),
            cut in any::<prop::sample::Index>(),
            changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6),
        ) {
            let mut bytes = picture(KINDS[kind]);
            for (at, byte) in changes {
                let at = at.index(bytes.len());
                bytes[at] = byte;
            }
            bytes.truncate(cut.index(bytes.len() + 1));
            if let Ok(made) = embed(&bytes, None, &made_from(1)) {
                prop_assert_eq!(xmp::making_in(&made).is_some(), true);
            }
        }
    }
}
