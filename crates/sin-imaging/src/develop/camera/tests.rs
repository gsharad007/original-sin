use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};

use sin_catalog::develop::{Patch, Spot};

use super::*;

fn read(picture: DynamicImage, from: (i64, i64)) -> [[f32; 4]; 6] {
    let camera = Camera::new(Cow::Owned(picture), &Develop::default());
    let (mut out, mut apart) = ([[-1.0; 4]; 6], [[-1.0; 6]; 4]);
    camera.read(from, out.as_mut_slice());
    camera.read(from, apart.each_mut().map(<[f32; 6]>::as_mut_slice));
    let again = std::array::from_fn(|at| apart.map(|line| line[at]));
    assert_eq!(out, again, "the same with the colours apart");
    out
}

fn byte(at: u32) -> u8 {
    u8::try_from(at).expect("small")
}

#[test]
fn past_the_edges_the_pixels_at_the_edge_carry_on() {
    let picture = RgbImage::from_fn(3, 2, |x, y| Rgb([byte(x) * 10, byte(y), 7]));
    let reds = |from| read(picture.clone().into(), from).map(|pixel| pixel[0]);
    assert_eq!(reds((-2, 0)), [0.0, 0.0, 0.0, 10.0, 20.0, 20.0]);
    assert_eq!(reds((1, 0)), [10.0, 20.0, 20.0, 20.0, 20.0, 20.0]);
    assert_eq!(reds((-9, 0)), [0.0; 6]);
    assert_eq!(reds((9, 0)), [20.0; 6]);
    let rows = [-4, 0, 1, 8].map(|row| read(picture.clone().into(), (0, row))[0]);
    assert_eq!(rows, [0.0, 0.0, 1.0, 1.0].map(|green| [0.0, green, 7.0, 255.0]));
}

#[test]
fn pictures_of_every_kind_are_read_on_one_scale() {
    let deep = ImageBuffer::from_pixel(2, 2, Rgb([257_u16, 65_535, 100]));
    assert_eq!(read(deep.into(), (0, 0))[1], [1.0, 255.0, 100.0 / 257.0, 255.0]);
    let clear = ImageBuffer::from_pixel(2, 2, Rgba([514_u16, 0, 257, 257]));
    assert_eq!(read(clear.into(), (0, 0))[1], [2.0, 0.0, 1.0, 1.0]);
    let glass = RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 4]));
    assert_eq!(read(glass.into(), (0, 0))[1], [1.0, 2.0, 3.0, 4.0]);
    let grey = GrayImage::from_pixel(2, 2, Luma([9]));
    assert_eq!(read(grey.into(), (0, 0))[1], [9.0, 9.0, 9.0, 255.0]);
    let fine = ImageBuffer::from_pixel(2, 2, Luma([300_u16]));
    assert!((read(fine.into(), (0, 0))[1][2] - 300.0 / 257.0).abs() < 1e-5, "not rounded");
}

#[test]
fn only_a_picture_of_another_kind_is_copied_and_only_a_deep_one_takes_more_memory() {
    let kept =
        |picture: DynamicImage| matches!(readable(Cow::Borrowed(&picture)), Cow::Borrowed(_));
    assert!(kept(DynamicImage::new_rgb8(2, 2)) && kept(DynamicImage::new_rgba8(2, 2)));
    assert!(kept(DynamicImage::new_rgb16(2, 2)) && kept(DynamicImage::new_rgba16(2, 2)));
    let copied = |picture: DynamicImage| Camera::new(Cow::Owned(picture), &Develop::default());
    let grey = copied(DynamicImage::new_luma8(2, 2));
    assert!(matches!(grey.picture(), DynamicImage::ImageRgba8(_)));
    let fine = copied(DynamicImage::new_luma16(2, 2));
    assert!(matches!(fine.picture(), DynamicImage::ImageRgba16(_)));
    let is_clear = |picture| copied(picture).is_clear();
    assert!(is_clear(DynamicImage::new_rgba8(2, 2)) && !is_clear(DynamicImage::new_rgb8(2, 2)));
}

#[test]
fn a_picture_without_pixels_has_nothing_to_put_right() {
    let spot = Spot::new(0.5, 0.5, 0.5).expect("spot");
    let recipe =
        Develop { red_eye: vec![spot], patches: vec![Patch::heal(spot)], ..Develop::default() };
    for size in [(0, 3), (3, 0)] {
        let empty = DynamicImage::new_rgb8(size.0, size.1);
        assert_eq!(Camera::new(Cow::Owned(empty), &recipe).size(), size);
    }
}

#[test]
fn a_picture_widened_to_16_bits_loses_nothing() {
    let picture = RgbImage::from_fn(300, 5, |x, y| Rgb([byte(x % 256), byte(y), 200]));
    let picture = DynamicImage::ImageRgb8(picture);
    assert_eq!(deepened(&picture), picture.to_rgba16());
    assert_eq!(deepened(&DynamicImage::new_rgb8(0, 3)).dimensions(), (0, 3));
}
