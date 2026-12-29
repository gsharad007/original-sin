#![no_main]

use image::{Rgb, RgbImage};
use libfuzzer_sys::fuzz_target;
use sin_raw::Look;

/// A camera's JPEG to fit to: some colours, so a fit can be tried.
fn look() -> Option<Look> {
    let picture = RgbImage::from_fn(64, 48, |x, y| {
        let byte = |v: u32| u8::try_from(v % 256).unwrap_or(0);
        Rgb([byte(x * 4), byte(y * 5), byte((x + y) * 3)])
    });
    Some(Look { picture, size: (128, 96) })
}

// WHY: no panic, and no more memory asked for than the file could fill
fuzz_target!(|data: &[u8]| {
    if let Some(picture) = sin_raw::develop(data, None, look) {
        assert!(picture.width() > 0 && picture.height() > 0);
    }
    drop(sin_raw::develop(data, Some(16), look));
    drop(sin_raw::details(data));
    drop(sin_raw::size(data));
});
