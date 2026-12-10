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
    let described = pixel(&into_srgb(red(), Some(&Source::Cicp { primaries: 12, transfer: 13 })));
    let profiled = pixel(&into_srgb(red(), Some(&p3())));
    assert!(described.iter().zip(profiled).all(|(&a, b)| a.abs_diff(b) <= 1), "{described:?}");
    let unknown = Source::Cicp { primaries: 3, transfer: 13 };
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
