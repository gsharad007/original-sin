use exif::Field;
use exif::experimental::Writer;
use image::{GrayImage, ImageBuffer, Luma, Rgb, RgbImage, Rgba};

use super::*;

fn p3() -> Source {
    Source::Profile(ColorProfile::new_display_p3().encode().expect("encoded"))
}

fn pixel(picture: &DynamicImage) -> [u8; 4] {
    picture.to_rgba8().get_pixel(0, 0).0
}

#[test]
fn display_p3_colours_come_out_brighter_in_srgb() {
    let red = DynamicImage::from(RgbImage::from_pixel(70, 70, Rgb([200, 60, 60])));
    let [r, g, b, a] = pixel(&into_srgb(red, Some(&p3())));
    assert!(r > 200 && g < 60 && b < 60 && a == 255, "{r} {g} {b}: a deeper red");
    let clear = DynamicImage::from(ImageBuffer::from_pixel(3, 3, Rgba([200_u8, 60, 60, 99])));
    assert_eq!(pixel(&into_srgb(clear, Some(&p3())))[3], 99, "see-through stays so");
    let deep = DynamicImage::from(ImageBuffer::from_pixel(2, 2, Rgb([51_400_u16, 15_420, 15_420])));
    let deep = into_srgb(deep, Some(&p3()));
    assert!(deep.as_rgb16().is_some_and(|d| d.get_pixel(0, 0).0[0] > 51_400), "16 bits too");
    let clear16 = ImageBuffer::from_pixel(2, 2, Rgba([51_400_u16, 15_420, 15_420, 7]));
    let clear16 = into_srgb(DynamicImage::from(clear16), Some(&p3()));
    assert!(clear16.as_rgba16().is_some_and(|d| d.get_pixel(0, 0).0[3] == 7));
}

#[test]
fn colours_described_by_code_points_turn_like_their_profiles() {
    let red = || DynamicImage::from(RgbImage::from_pixel(4, 4, Rgb([200, 60, 60])));
    let described = pixel(&into_srgb(
        red(),
        Some(&Source::Cicp { primaries: 12, transfer: 13, brightest: None }),
    ));
    let profiled = pixel(&into_srgb(red(), Some(&p3())));
    assert!(described.iter().zip(profiled).all(|(&a, b)| a.abs_diff(b) <= 1), "{described:?}");
    let unknown = Source::Cicp { primaries: 3, transfer: 13, brightest: None };
    assert_eq!(pixel(&into_srgb(red(), Some(&unknown))), [200, 60, 60, 255], "reserved: left");
}

#[test]
fn adobe_rgb_is_turned_and_srgb_left_alone() {
    let green = || DynamicImage::from(RgbImage::from_pixel(4, 4, Rgb([90, 160, 90])));
    let [_, g, _, _] = pixel(&into_srgb(green(), Some(&Source::AdobeRgb)));
    assert!(g > 160, "a deeper green: {g}");
    let srgb = Source::Profile(ColorProfile::new_srgb().encode().expect("encoded"));
    assert_eq!(pixel(&into_srgb(green(), Some(&srgb))), [90, 160, 90, 255], "untouched");
    assert_eq!(pixel(&into_srgb(green(), None)), [90, 160, 90, 255]);
    let broken = Source::Profile(b"not a profile".to_vec());
    assert_eq!(pixel(&into_srgb(green(), Some(&broken))), [90, 160, 90, 255]);
    let grey = DynamicImage::from(GrayImage::from_pixel(2, 2, Luma([77])));
    assert_eq!(pixel(&into_srgb(grey, Some(&p3()))), [77, 77, 77, 255], "grey stays grey");
    let grey_profile = ColorProfile::new_gray_with_gamma(2.2).encode().expect("encoded");
    assert_eq!(
        pixel(&into_srgb(green(), Some(&Source::Profile(grey_profile)))),
        [90, 160, 90, 255]
    );
}

/// A JPEG whose Exif says what a camera set to Adobe RGB says.
fn adobe_jpeg() -> Vec<u8> {
    let space =
        Field { tag: Tag::ColorSpace, ifd_num: In::PRIMARY, value: Value::Short(vec![0xFFFF]) };
    let rule = Field {
        tag: Tag::InteroperabilityIndex,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![b"R03".to_vec()]),
    };
    let mut writer = Writer::new();
    writer.push_field(&space);
    writer.push_field(&rule);
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, true).expect("exif");
    let tiff = tiff.into_inner();
    let length = u16::try_from(2 + 6 + tiff.len()).expect("small");
    let app1 = [&[0xFF, 0xE1], length.to_be_bytes().as_slice(), b"Exif\0\0", &tiff].concat();
    let jpeg = crate::picture::encode_jpeg(&DynamicImage::from(RgbImage::new(4, 4)), 90);
    [&jpeg[..2], &app1, &jpeg[2..]].concat()
}

#[test]
fn a_camera_set_to_adobe_rgb_is_believed_without_a_profile() {
    assert_eq!(source(&adobe_jpeg(), None), Some(Source::AdobeRgb));
    let plain = crate::picture::encode_jpeg(&DynamicImage::from(RgbImage::new(4, 4)), 90);
    assert_eq!(source(&plain, None), None, "no Exif: sRGB");
    assert_eq!(source(b"junk", Some(vec![1, 2])), Some(Source::Profile(vec![1, 2])));
}

#[test]
fn a_wide_screen_is_given_its_own_colours() {
    let red = RgbaImage::from_pixel(80, 80, Rgba([255, 0, 0, 255]));
    let shown = Screen::display_p3().expect("p3").show(red);
    let [r, g, b, a] = shown.get_pixel(79, 79).0;
    assert!(r < 255 && g > 0 && b > 0 && a == 255, "{r} {g} {b}: sRGB red is inside P3");
    let profile = ColorProfile::new_display_p3().encode().expect("encoded");
    assert!(Screen::from_profile(&profile).is_ok());
    assert!(Screen::from_profile(b"junk").is_err());
    let grey = ColorProfile::new_gray_with_gamma(2.2).encode().expect("encoded");
    assert!(Screen::from_profile(&grey).is_err_and(|why| why.contains("red, green and blue")));
    assert_eq!(format!("{:?}", Screen::display_p3().expect("p3")), "Screen");
}

/// A JPEG of one colour that carries the Display P3 profile, as iPhones
/// save them.
fn p3_jpeg(side: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95);
    let profile = ColorProfile::new_display_p3().encode().expect("encoded");
    image::ImageEncoder::set_icc_profile(&mut encoder, profile).expect("profile");
    let picture = RgbImage::from_pixel(side, side, Rgb([200, 60, 60]));
    picture.write_with_encoder(encoder).expect("jpeg");
    bytes
}

#[test]
fn photos_are_decoded_into_srgb_whole_or_scaled() {
    let path = std::path::Path::new("a.jpg");
    let whole = crate::picture::decode(&p3_jpeg(16), path).expect("decoded");
    assert!(pixel(&whole)[0] > 205, "{:?}", pixel(&whole));
    let scaled = crate::scale::jpeg_at(&p3_jpeg(256), 32).expect("scaled");
    assert!(pixel(&scaled)[0] > 205 && scaled.width() == 32, "{:?}", pixel(&scaled));
}

/// A row of 16-bit pixels, one for each colour given.
fn deep_row(colours: &[[u16; 3]]) -> DynamicImage {
    let width = u32::try_from(colours.len()).expect("few");
    let samples = colours.iter().flatten().copied().collect();
    DynamicImage::from(ImageBuffer::<Rgb<u16>, _>::from_raw(width, 1, samples).expect("sized"))
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 65535")]
fn coded(signal: f32) -> u16 {
    (signal * 65535.0).round() as u16
}

/// The PQ samples of grey light of `nits`.
fn pq(nits: f32) -> [u16; 3] {
    [coded(hdr::pq_signal(nits)); 3]
}

/// Each pixel's sRGB samples, after turning.
fn shown(picture: DynamicImage, source: &Source) -> Vec<[u16; 3]> {
    into_srgb(picture, Some(source)).into_rgb16().pixels().map(|pixel| pixel.0).collect()
}

/// Linear light from 0 to 1 of a 16-bit sRGB sample.
fn linear(sample: u16) -> f32 {
    let coded = f32::from(sample) / 65535.0;
    if coded <= 0.04045 { coded / 12.92 } else { ((coded + 0.055) / 1.055).powf(2.4) }
}

#[test]
fn pq_pictures_keep_their_highlights() {
    let source = Source::Cicp { primaries: 9, transfer: 16, brightest: None };
    let levels = [0.0, 20.0, 50.0, 100.0, 203.0, 400.0, 700.0, 1000.0, 4000.0];
    let out = shown(deep_row(&levels.map(pq)), &source);
    assert!(
        out.iter().all(|[r, g, b]| r.abs_diff(*g) <= 2 && g.abs_diff(*b) <= 2),
        "grey stays grey"
    );
    let greys: Vec<u16> = out.iter().map(|pixel| pixel[1]).collect();
    assert!(greys[..8].windows(2).all(|two| two[0] < two[1]), "{greys:?}: no two alike");
    assert_eq!(&greys[7..], [65535, 65535], "the brightest held, and beyond, is white");
    assert!((linear(greys[2]) - 50.0 / 203.0).abs() < 0.002, "dim light is kept as it is");
    let white = linear(greys[4]);
    assert!((0.75..0.95).contains(&white), "{white}: paper white a little under the screen's");
    let brighter = Source::Cicp { primaries: 9, transfer: 16, brightest: Some(4000) };
    let eased = shown(deep_row(&levels.map(pq)), &brighter);
    assert!(eased[7][1] < 65000 && eased[8][1] == 65535, "a file's own brightest is believed");
}

#[test]
fn hlg_pictures_show_as_on_a_display_of_1000_nits() {
    let hlg = Source::Cicp { primaries: 9, transfer: 18, brightest: Some(4000) };
    let signals = [0.0, 0.25, 0.5, 0.75, 1.0].map(|signal| [coded(signal); 3]);
    let out = shown(deep_row(&signals), &hlg);
    let greys: Vec<u16> = out.iter().map(|pixel| pixel[1]).collect();
    assert!(greys.windows(2).all(|two| two[0] < two[1]) && greys[4] == 65535, "{greys:?}");
    // Three quarters of the signal is paper white, 203 nits, as in BT.2408.
    let perceptual = Source::Cicp { primaries: 9, transfer: 16, brightest: None };
    let paper = shown(deep_row(&[pq(203.0)]), &perceptual)[0][1];
    assert!(greys[3].abs_diff(paper) < 400, "{} against {paper}", greys[3]);
}

#[test]
fn bright_colours_keep_their_hue() {
    // Orange in BT.709's primaries, far brighter than white.
    let source = Source::Cicp { primaries: 1, transfer: 16, brightest: Some(4000) };
    let light = [2000.0, 1000.0, 0.0].map(|nits| coded(hdr::pq_signal(nits)));
    let [r, g, b] = shown(deep_row(&[light]), &source)[0];
    let ratio = linear(g) / linear(r);
    assert!((ratio - 0.5).abs() < 0.01 && b == 0, "{r} {g} {b}: still orange, not yellow");
    // BT.2020's green, past what sRGB shows, comes in whole, not clipped.
    let green = Source::Cicp { primaries: 9, transfer: 16, brightest: None };
    let [r, g, b] = shown(deep_row(&[[0, coded(hdr::pq_signal(500.0)), 0]]), &green)[0];
    assert!(g == 65535 && r == 0 && b < 20_000, "{r} {g} {b}");
}

#[test]
fn the_spline_meets_the_light_it_keeps() {
    let tone = hdr::Tone::new(9, 16, Some(1000)).expect("PQ");
    let mut last = 0.0;
    for step in 1..=400 {
        let nits = f32::from(u16::try_from(step).expect("small")) * 2.5;
        let eased = tone.eased(nits);
        assert!(eased >= last && eased <= nits + 0.01, "{nits}: {eased} after {last}");
        assert!(eased - last < 3.0, "no jump at the knee: {last} to {eased}");
        last = eased;
    }
    assert!((last - hdr::WHITE).abs() < 0.5, "1000 nits comes to white: {last}");
    let sdr = hdr::Tone::new(1, 13, None);
    assert!(sdr.is_none() && hdr::Tone::new(3, 16, None).is_none(), "neither PQ nor known");
}
