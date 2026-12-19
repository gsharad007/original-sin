use image::Rgb;

use super::*;

fn rgb([red, green, blue]: [u8; 3]) -> [f32; 3] {
    [red, green, blue].map(f32::from)
}

#[test]
fn each_colour_goes_to_its_own_plane() {
    let picture =
        RgbImage::from_fn(2, 2, |x, y| Rgb([10 * u8::from(x == 1), 20, u8::from(y == 1)]));
    let planes = planes(&picture, 2, rgb);
    assert_eq!(planes.len(), 12, "three planes of four");
    assert_eq!(&planes[..4], [0.0, 10.0, 0.0, 10.0], "red, row by row");
    assert_eq!(&planes[4..8], [20.0; 4], "then green");
    assert_eq!(&planes[8..], [0.0, 0.0, 1.0, 1.0], "then blue");
}

#[test]
fn a_smaller_picture_is_padded_and_a_larger_one_cut() {
    let small = RgbImage::from_pixel(1, 1, Rgb([5, 6, 7]));
    let bgr = |[red, green, blue]: [u8; 3]| rgb([blue, green, red]);
    assert_eq!(
        planes(&small, 2, bgr),
        [7.0, 0.0, 0.0, 0.0, 6.0, 0.0, 0.0, 0.0, 5.0, 0.0, 0.0, 0.0]
    );
    let large = RgbImage::from_pixel(3, 3, Rgb([1, 1, 1]));
    assert_eq!(planes(&large, 2, rgb), [1.0; 12]);
}

#[test]
fn the_middle_square_is_cut_from_the_scaled_picture() {
    let wide = RgbImage::from_fn(300, 100, |x, _| Rgb([u8::from(x >= 150) * 255, 0, 0]));
    let square = middle_square(&wide, (50, 60), FilterType::Triangle).expect("square");
    assert_eq!(square.dimensions(), (50, 50));
    assert!(square.get_pixel(10, 25).0[0] < 10 && square.get_pixel(40, 25).0[0] > 245);
    assert!(middle_square(&RgbImage::new(0, 10), (50, 60), FilterType::Triangle).is_none());
    let tiny = middle_square(&RgbImage::new(3, 2), (50, 50), FilterType::Triangle);
    assert_eq!(tiny.map(|square| square.dimensions()), Some((50, 50)), "scaled up");
}

#[test]
fn errors_say_what_went_wrong() {
    let missing = Error::from(std::io::Error::from(std::io::ErrorKind::NotFound));
    assert!(missing.to_string().starts_with("the model file could not be read"), "{missing}");
    assert_eq!(Error("no output".into()).to_string(), "no output");
}

#[test]
fn colours_are_centred_on_what_the_model_learnt_from() {
    let centred = centred([255, 0, 51], [0.5, 0.0, 0.2], [0.5, 1.0, 0.1]);
    assert_eq!(centred, [1.0, 0.0, 0.0]);
}

#[cfg(feature = "tract")]
#[test]
fn a_tensor_holds_one_picture_of_three_planes() {
    let picture = RgbImage::from_pixel(2, 2, Rgb([1, 2, 3]));
    let tensor = tensor(&picture, 3, rgb).expect("tensor");
    assert_eq!(tensor.shape(), [1, 3, 3, 3]);
    let values = tensor.try_as_plain_ram().expect("in memory");
    assert_eq!(values.as_slice::<f32>().expect("floats")[..2], [1.0, 1.0]);
}
