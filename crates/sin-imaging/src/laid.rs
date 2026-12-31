//! Pictures laid one on another.

use image::{Pixel, Rgba, RgbaImage};
use rayon::prelude::*;
use sin_cast::SaturatingFrom;

/// Lays a picture on the canvas, its corner at a place that may lie off
/// it, its clear parts letting the canvas show.
pub fn lay(canvas: &mut RgbaImage, picture: &RgbaImage, (x, y): (i64, i64)) {
    let ahead = |at: i64| usize::saturating_from(at);
    let row = |picture: &RgbaImage| usize::saturating_from(picture.width()).max(1);
    let (across, own) = (row(canvas), row(picture));
    let under = canvas.as_chunks_mut::<4>().0.par_chunks_mut(across).skip(ahead(y));
    let over = picture.as_chunks::<4>().0.par_chunks(own).skip(ahead(-y));
    under.zip(over).for_each(|(under, over)| {
        let under = under.get_mut(ahead(x)..).unwrap_or_default();
        covered(under, over.get(ahead(-x)..).unwrap_or_default());
    });
}

/// A row of pixels with another laid on it.
fn covered(under: &mut [[u8; 4]], over: &[[u8; 4]]) {
    for (under, over) in under.iter_mut().zip(over) {
        let mut blended = Rgba(*under);
        blended.blend(&Rgba(*over));
        *under = blended.0;
    }
}

#[cfg(test)]
mod tests {
    use image::imageops;

    use super::*;

    #[test]
    fn a_picture_lies_as_it_does_pixel_by_pixel_wherever_it_is_put() {
        let shade = |value: u32| u8::try_from(value % 256).expect("low");
        let canvas = RgbaImage::from_fn(40, 30, |x, y| Rgba([shade(x * 6), shade(y * 8), 90, 255]));
        let cover = |at: u32| if at.is_multiple_of(3) { 0 } else { shade(at % 3 * 90 + 75) };
        let picture = RgbaImage::from_fn(17, 11, |x, y| {
            Rgba([shade(x * 15), 200, shade(y * 20), cover(x + y)])
        });
        for at in [(3, 4), (-5, -6), (33, 25), (-17, 0), (40, 3), (-900, 900), (0, 0)] {
            let (mut found, mut expected) = (canvas.clone(), canvas.clone());
            lay(&mut found, &picture, at);
            imageops::overlay(&mut expected, &picture, at.0, at.1);
            assert_eq!(found, expected, "at {at:?}");
        }
        let mut none = RgbaImage::new(0, 0);
        lay(&mut none, &picture, (0, 0));
        assert_eq!(none.dimensions(), (0, 0));
    }
}
