use image::{Rgb, RgbImage};

use super::*;

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let byte = |v: u32| u8::try_from(v % 256).unwrap_or(0);
    let image = RgbImage::from_fn(width, height, |x, y| Rgb([byte(x), byte(y), 90]));
    encode_jpeg(&DynamicImage::ImageRgb8(image), 90)
}

#[test]
fn a_fake_raw_shows_its_largest_preview() {
    let mut raw = b"II*\0 not really a tiff ".to_vec();
    raw.extend(jpeg(16, 12));
    raw.extend(b"\xFF\xD8\xFF garbage that is not a jpeg");
    raw.extend(jpeg(64, 48));
    let image = decode(&raw, Path::new("a.CR2")).expect("preview");
    assert_eq!((image.width(), image.height()), (64, 48));
    assert!(decode(&raw, Path::new("a.jpg")).is_some());
    assert!(embedded_preview(b"nothing here").is_none());
}

#[test]
fn a_dng_is_developed_and_its_preview_kept_for_thumbnails() {
    use sin_raw::fixture::{Dng, RGGB};
    let mut dng = Dng::bayer(8, 6, RGGB, &[20_000; 48]).bytes();
    dng.extend(jpeg(64, 48));
    let size = |image: Option<DynamicImage>| image.map(|image| (image.width(), image.height()));
    assert_eq!(size(decode(&dng, Path::new("a.dng"))), Some((8, 6)));
    assert_eq!(size(decode_at(&dng, Path::new("a.DNG"), 1000)), Some((8, 6)));
    assert_eq!(size(decode_at(&dng, Path::new("a.dng"), 64)), Some((64, 48)));
    assert_eq!(
        size(decode_at(&dng, Path::new("a.dng"), THUMB_SIDE)),
        Some((8, 6)),
        "too small a preview"
    );
    let mut other = b"II*\0 not really a tiff ".to_vec();
    other.extend(jpeg(64, 48));
    assert_eq!(size(decode_at(&other, Path::new("a.nef"), 1000)), Some((64, 48)));
    let bare = Dng::bayer(8, 6, RGGB, &[20_000; 48]).bytes();
    assert_eq!(size(decode_at(&bare, Path::new("a.dng"), 64)), Some((8, 6)));
    assert_eq!(size(decode_at(b"nothing", Path::new("a.dng"), 64)), None);
}

#[test]
fn a_heic_photo_is_read_as_the_picture_kept_of_it_where_that_is_enough() {
    let bytes = include_bytes!("../../tests/fixtures/thumbed.heic");
    let across = |side| decode_at(bytes, Path::new("a.heic"), side).map(|image| image.width());
    assert_eq!([256, 320, 321].map(across), [Some(320), Some(320), Some(640)]);
}

#[test]
fn a_preview_is_read_smaller_only_where_it_is_twice_as_large() {
    let preview = jpeg(100, 50);
    let small = preview_at(&[], &preview, 50).expect("twice as large");
    assert!((50..100).contains(&small.width()), "{} across", small.width());
    assert!(preview_at(&[], &preview, 51).is_none());
}

/// A scene of a grey ramp above blocks of colour, in linear sRGB.
fn scene(x: u32, y: u32) -> [f64; 3] {
    const BLOCKS: [[f64; 3]; 4] =
        [[0.60, 0.08, 0.05], [0.08, 0.45, 0.06], [0.05, 0.10, 0.55], [0.55, 0.50, 0.06]];
    if y < 24 {
        return [0.02 + 0.7 * f64::from(x) / 127.0; 3];
    }
    BLOCKS[usize::saturating_from(x / 32)]
        .map(|v| v * [1.0, 0.5, 0.25][usize::saturating_from(((y - 24) / 24).min(2))])
}

fn srgb(v: f64) -> u8 {
    let encoded =
        if v <= 0.003_130_8 { v * 12.92 } else { 1.055f64.mul_add(v.powf(1.0 / 2.4), -0.055) };
    u8::saturating_from((encoded * 255.0).round().clamp(0.0, 255.0))
}

/// The sensor's readings of the scene under light far from white, above
/// a black of 512, as little-endian words.
fn sony_readings() -> Vec<u8> {
    let light = [0.5, 1.0, 0.7];
    (0..128 * 96_u32)
        .flat_map(|at| {
            let (x, y) = (at % 128, at / 128);
            let colour =
                [[0, 1], [1, 2]][usize::saturating_from(y % 2)][usize::saturating_from(x % 2)];
            let reading = (scene(x, y)[colour] * light[colour]).mul_add(15_000.0, 512.0);
            u16::saturating_from(reading.round()).to_le_bytes()
        })
        .collect()
}

/// A Sony raw file of the scene, 128 by 96, its readings stored as they
/// are under light far from white, with the camera's own JPEG of it at
/// half the size.
fn sony_raw() -> Vec<u8> {
    use sin_raw::fixture::{CameraFile, Value};
    let look = RgbImage::from_fn(64, 48, |x, y| Rgb(scene(x * 2, y * 2).map(srgb)));
    let file = CameraFile {
        main: vec![(271, Value::Text("SONY".into()))],
        raw: [(254, 0), (256, 128), (257, 96), (258, 14), (259, 1), (262, 32803)]
            .map(|(tag, value)| (tag, Value::Longs(vec![value])))
            .into_iter()
            .chain([(33422, Value::Bytes(vec![0, 1, 1, 2])), (0x7310, Value::Shorts(vec![512; 4]))])
            .collect(),
        data: sony_readings(),
        jpeg: encode_jpeg(&DynamicImage::ImageRgb8(look), 95),
        ..CameraFile::default()
    };
    file.bytes()
}

#[test]
fn a_cameras_raw_file_develops_in_the_colours_of_its_own_jpeg() {
    let raw = sony_raw();
    let shown = decode(&raw, Path::new("a.ARW")).expect("developed");
    assert_eq!((shown.width(), shown.height()), (128, 96), "the sensor, not the preview");
    for (x, y) in [(16, 36), (48, 60), (80, 84), (112, 36), (100, 12)] {
        let wanted = scene(x, y).map(srgb);
        assert!(near(&shown, (x, y), wanted, 8), "{x}, {y}: {wanted:?}");
    }
    let size = |image: Option<DynamicImage>| image.map(|image| (image.width(), image.height()));
    let small = [(32, (32, 24)), (33, (64, 48))];
    for (side, expected) in small {
        let found = size(decode_at(&raw, Path::new("a.arw"), side));
        assert_eq!(found, Some(expected), "the camera's JPEG, no smaller than {side}");
    }
    assert_eq!(size(decode_at(&raw, Path::new("a.arw"), 2000)), Some((128, 96)));
    let picture = RgbImage::from_pixel(64, 48, Rgb([90, 90, 90]));
    let unlike = || Some(sin_raw::Look { picture, size: (128, 96) });
    assert!(sin_raw::develop(&raw, None, unlike).is_none(), "nothing to fit to");
}

#[test]
fn sensor_data_kept_as_lossless_jpeg_is_no_preview() {
    let mut raw = b"II*\0 a raw file ".to_vec();
    raw.extend(jpeg(32, 24));
    raw.extend([
        0xFF, 0xD8, 0xFF, 0xC4, 0, 3, 0, 0xFF, 0xC3, 0, 11, 12, 16, 0, 16, 0, 1, 1, 0x11, 0,
    ]);
    let preview = embedded_preview(&raw).expect("a preview");
    assert_eq!(imagesize::blob_size(preview).map(|size| size.width).ok(), Some(32));
}

/// A JPEG's start and a frame header: how it is coded, the bits of a
/// colour, its height and width, and how many colours it names and has.
fn framed(marker: u8, bits: u8, (count, listed): (u8, usize)) -> Vec<u8> {
    let length = u8::try_from(8 + listed * 3).expect("short");
    let head = [0xFF, 0xD8, 0xFF, marker, 0, length, bits, 0x20, 0, 0x30, 0, count];
    [&head[..], &vec![1; listed * 3], &[0xFF, 0xDA, 0, 2]].concat()
}

#[test]
fn sensor_data_that_only_starts_like_a_jpeg_is_no_preview() {
    let real = jpeg(32, 24);
    let length = |raw: &[u8]| embedded_preview(raw).map(<[u8]>::len);
    let (whole, sensor) = (framed(0xC0, 8, (3, 3)), framed(0xC0, 8, (0x42, 3)));
    assert_eq!(length(&[&whole[..], &real].concat()), Some(whole.len() + real.len()));
    let others = [(0xC0, 8, (3, 5)), (0xC0, 0x9A, (3, 3)), (0xC5, 8, (3, 3))];
    let others = others.map(|(marker, bits, count)| framed(marker, bits, count));
    for bytes in others.iter().chain([&sensor]) {
        assert_eq!(length(&[&bytes[..], &real].concat()), Some(real.len()), "{bytes:x?}");
    }
    assert_eq!(length(whole.get(..14).expect("longer")), None, "cut short");
}

#[test]
fn phone_heic_photos_show_upright_and_videos_never_load_whole() {
    let root = tempfile::tempdir().expect("temp");
    let heic = include_bytes!("../../tests/fixtures/turned.heic");
    fs::write(root.path().join("a.HEIC"), heic).expect("write");
    let shown = base(root.path(), Path::new("a.HEIC"), 48).expect("decoded");
    assert_eq!((shown.width(), shown.height()), (32, 48), "upright, then fitted");
    fs::write(root.path().join("clip.mp4"), b"not a video").expect("write");
    assert!(base(root.path(), Path::new("clip.mp4"), 48).is_none());
}

/// The pixel at `x`, `y`, and whether it is within `within` levels of
/// `wanted`.
fn near(image: &DynamicImage, (x, y): (u32, u32), wanted: [u8; 3], within: u8) -> bool {
    let found = image.to_rgb8().get_pixel(x, y).0;
    found.iter().zip(wanted).all(|(&found, wanted)| found.abs_diff(wanted) <= within)
}

#[test]
fn avif_photos_show_upright_in_srgb_whole_or_scaled() {
    let deep = include_bytes!("../../../sin-avif/tests/fixtures/deep.avif");
    let shown = decode(deep, Path::new("deep.avif")).expect("decoded");
    // WHY: the Display P3 colours turned by LittleCMS instead
    assert!(near(&shown, (32, 24), [136, 132, 119], 4));
    assert!(near(&shown, (6, 6), [255, 0, 0], 4), "P3 red is past sRGB's");
    assert!(near(&shown, (60, 44), [20, 49, 227], 4));
    let turned = include_bytes!("../../../sin-avif/tests/fixtures/turned.avif");
    let small = decode_at(turned, Path::new("turned.AVIF"), 16).expect("decoded");
    assert_eq!((small.width(), small.height()), (48, 64), "whole and upright");
    assert!(decode(&turned[..200], Path::new("cut.avif")).is_none());
}

#[test]
fn high_dynamic_range_photos_are_brought_down_not_clipped() {
    let pq = include_bytes!("../../../sin-avif/tests/fixtures/pq.avif");
    let shown = decode(pq, Path::new("pq.avif")).expect("decoded").into_rgb16();
    // WHY: eight bands from half a nit to 1000 of 2000; the spline flattens near the top
    let bands: Vec<u16> = (0..8).map(|band| shown.get_pixel(band * 8 + 4, 10).0[1]).collect();
    assert!(bands.windows(2).all(|two| two[0] + 300 < two[1]), "{bands:?}");
    assert!(bands[7] < 65_500, "{bands:?}");
    let [r, g, b] = shown.get_pixel(52, 2).0;
    assert!(r > g && g > b, "{r} {g} {b}: the orange patch stays orange");
    // WHY: libheif's 10-bit HLG of 0 to 1; three quarters is paper white, a little under white
    let hlg = include_bytes!("../../tests/fixtures/hlg.heic");
    let shown = decode(hlg, Path::new("hlg.heic")).expect("decoded").into_rgb16();
    let bands: Vec<u16> = (0..8).map(|band| shown.get_pixel(band * 8 + 4, 8).0[1]).collect();
    assert!(bands.windows(2).all(|two| two[0] < two[1]) && bands[7] == 65_535, "{bands:?}");
    assert!((55_000..61_000).contains(&bands[4]), "{bands:?}");
}

#[test]
fn rotation_turns_clockwise_in_quarters() {
    let image = DynamicImage::ImageRgb8(RgbImage::new(4, 2));
    assert_eq!(rotated(image.clone(), Rotation::quarter_turns(1)).width(), 2);
    assert_eq!(rotated(image.clone(), Rotation::quarter_turns(2)).width(), 4);
    assert_eq!(rotated(image.clone(), Rotation::quarter_turns(3)).height(), 4);
    assert_eq!(rotated(image, Rotation::default()).width(), 4);
}

#[test]
fn fitting_shrinks_but_never_enlarges() {
    let big = DynamicImage::ImageRgb8(RgbImage::new(400, 200));
    assert_eq!(fitted(big, 100).width(), 100);
    let small = DynamicImage::ImageRgb8(RgbImage::new(40, 20));
    assert_eq!(fitted(small, 100).width(), 40);
}

/// A library with one photo, `a.jpg`, and an empty thumbnail cache.
fn photo_and_cache() -> (tempfile::TempDir, tempfile::TempDir) {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    fs::write(root.path().join("a.jpg"), jpeg(600, 300)).expect("write");
    (root, cache)
}

#[test]
fn thumbnails_are_cached_by_content() {
    let (root, cache) = photo_and_cache();
    let content = ContentHash::from_bytes([7; 32]);
    let thumb =
        thumbnail(root.path(), Path::new("a.jpg"), content, Some(cache.path())).expect("thumb");
    assert_eq!(thumb.width(), THUMB_SIDE);
    fs::remove_file(root.path().join("a.jpg")).expect("remove");
    let again =
        thumbnail(root.path(), Path::new("a.jpg"), content, Some(cache.path())).expect("cached");
    assert_eq!(again.dimensions(), thumb.dimensions());
    assert!(thumbnail(root.path(), Path::new("a.jpg"), content, None).is_none());
}

#[test]
fn large_thumbnails_are_kept_beside_the_small_and_make_way_for_them() {
    let (root, cache) = photo_and_cache();
    let content = ContentHash::from_bytes([7; 32]);
    let plain = Develop::default();
    let make = |side| {
        let photo = (root.path(), Path::new("a.jpg"));
        developed_thumbnail_at(photo, (content, Some(cache.path())), (&plain, side))
    };
    let widths = [LARGE_THUMB_SIDE, THUMB_SIDE].map(|side| make(side).expect("thumb").width());
    assert_eq!(widths, [512, 256]);
    fs::remove_file(root.path().join("a.jpg")).expect("remove");
    assert_eq!(make(LARGE_THUMB_SIDE).expect("cached").width(), 512);
    let both = crate::thumbs::usage(cache.path());
    let ours = std::collections::HashSet::from([content]);
    let left = crate::thumbs::trim(cache.path(), both.bytes - 1, 0, &ours);
    assert_eq!((both.files, left.files), (2, 1));
    assert!(make(LARGE_THUMB_SIDE).is_none() && make(THUMB_SIDE).is_some());
}

#[test]
fn thumbnails_are_kept_ahead_only_when_missing() {
    let (root, cache) = photo_and_cache();
    let content = ContentHash::from_bytes([8; 32]);
    assert!(keep_thumbnail((root.path(), Path::new("a.jpg")), content, cache.path()));
    assert!(thumbnail_file(cache.path(), content).exists());
    fs::remove_file(root.path().join("a.jpg")).expect("remove");
    assert!(keep_thumbnail((root.path(), Path::new("a.jpg")), content, cache.path()));
    let other = ContentHash::from_bytes([9; 32]);
    assert!(!keep_thumbnail((root.path(), Path::new("a.jpg")), other, cache.path()));
}

#[test]
fn the_base_is_fitted_and_bad_files_give_none() {
    let root = tempfile::tempdir().expect("temp");
    fs::write(root.path().join("a.jpg"), jpeg(300, 100)).expect("write");
    let shown = base(root.path(), Path::new("a.jpg"), 150).expect("shown");
    assert_eq!((shown.width(), shown.height()), (150, 50));
    assert!(base(root.path(), Path::new("gone.jpg"), 150).is_none());
    fs::write(root.path().join("bad.jpg"), b"not a picture").expect("write");
    assert!(base(root.path(), Path::new("bad.jpg"), 150).is_none());
}

#[test]
fn thumbnails_show_the_edits() {
    let root = tempfile::tempdir().expect("temp");
    fs::write(root.path().join("a.jpg"), jpeg(1200, 600)).expect("write");
    let content = ContentHash::from_bytes([8; 32]);
    let make = |recipe: &Develop| {
        developed_thumbnail(root.path(), Path::new("a.jpg"), content, None, recipe)
    };
    let plain = make(&Develop::default()).expect("plain");
    let crop = sin_catalog::develop::Crop::new(0.0, 0.0, 0.25, 0.5);
    let cropped = make(&Develop { crop, ..Develop::default() }).expect("cropped");
    assert_eq!(cropped.dimensions(), (THUMB_SIDE, THUMB_SIDE), "made from the whole file");
    let grey = Develop { finish: sin_catalog::develop::Finish::BlackWhite, ..Develop::default() };
    let mono = make(&grey).expect("mono");
    assert_eq!(mono.dimensions(), plain.dimensions());
    assert!(mono.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
}

#[test]
fn png_encoding_round_trips_and_looks_are_stable() {
    let shade = |x: u32| u8::try_from(x * 8).unwrap_or(255);
    let image = DynamicImage::ImageRgb8(RgbImage::from_fn(32, 32, |x, _| Rgb([shade(x); 3])));
    let back = image::load_from_memory(&encode_png(&image)).expect("png");
    assert_eq!(back.to_rgb8(), image.to_rgb8());
    assert_eq!(looks_of(&image.to_rgba8()), looks_of(&back.to_rgba8()));
}

#[test]
fn histograms_count_every_pixel_per_level() {
    let mut image = RgbaImage::new(2, 1);
    image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
    image.put_pixel(1, 0, image::Rgba([255, 255, 255, 255]));
    let found = histogram(&image);
    assert_eq!((found.red[255], found.green[0], found.green[255]), (2, 1, 1));
    assert_eq!((found.luma[76], found.luma[255]), (1, 1));
    assert_eq!(found.blue.iter().sum::<u32>(), 2);
}

#[test]
fn a_colour_is_averaged_around_a_point_and_only_inside() {
    let image =
        RgbImage::from_fn(10, 10, |x, _| if x < 5 { Rgb([200, 100, 50]) } else { Rgb([0; 3]) });
    let image = DynamicImage::ImageRgb8(image);
    let sampled = colour_at(&image, (0.15, 0.5), 1).expect("inside");
    assert!(sampled.iter().zip([200.0, 100.0, 50.0]).all(|(a, b)| (a - b).abs() < 1e-9));
    let edge = colour_at(&image, (0.45, 0.0), 1).expect("at the edge");
    assert!((edge[0] - 200.0 * 2.0 / 3.0).abs() < 1e-9, "{edge:?}");
    assert_eq!(colour_at(&image, (1.0, 1.0), 0), Some([0.0; 3]));
    let even = DynamicImage::from(RgbImage::from_pixel(9, 9, Rgb([100, 50, 25])));
    for corner in [(0.0, 0.0), (1.0, 1.0)] {
        assert_eq!(colour_at(&even, corner, 3), Some([100.0, 50.0, 25.0]), "no darker at an edge");
    }
    assert_eq!(colour_at(&image, (1.2, 0.5), 1), None);
    assert_eq!(colour_at(&DynamicImage::new_rgb8(0, 0), (0.5, 0.5), 1), None);
}

#[test]
fn a_photo_in_an_added_folder_is_read_from_there_while_it_is_there() {
    let (root, added) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let path = added.path().join("a.jpg");
    fs::write(&path, jpeg(300, 100)).expect("write");
    let content = ContentHash::from_bytes([8; 32]);
    let read = || base_or_kept((root.path(), &path), (content, Some(root.path())), 150);
    assert!(read().is_some());
    fs::remove_file(&path).expect("remove");
    assert!(read().is_none(), "nor is a copy of it kept");
}
