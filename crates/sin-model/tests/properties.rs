//! Properties of laying a picture out as planes, over many pictures.

use image::{Rgb, RgbImage};
use proptest::prelude::*;
use sin_model::{middle_square, planes};

proptest! {
    #[test]
    fn every_pixel_lands_once_in_each_plane(width in 1_u32..12, height in 1_u32..12, side in 1_usize..12) {
        let picture = RgbImage::from_pixel(width, height, Rgb([1, 2, 3]));
        let laid = planes(&picture, side, |pixel| pixel.map(f32::from));
        let covered = width.min(u32::try_from(side).unwrap_or(0)) * height.min(u32::try_from(side).unwrap_or(0));
        let count = |value: f32| u32::try_from(laid.iter().filter(|&&v| (v - value).abs() < f32::EPSILON).count()).unwrap_or(0);
        prop_assert_eq!(laid.len(), 3 * side * side);
        prop_assert_eq!((count(1.0), count(2.0), count(3.0)), (covered, covered, covered));
    }

    #[test]
    fn the_middle_square_is_always_the_side_asked(width in 1_u32..400, height in 1_u32..400, side in 1_u32..64) {
        let picture = RgbImage::new(width, height);
        let square = middle_square(&picture, (side, side + 8), image::imageops::FilterType::Nearest);
        prop_assert_eq!(square.map(|square| square.dimensions()), Some((side, side)));
    }
}
