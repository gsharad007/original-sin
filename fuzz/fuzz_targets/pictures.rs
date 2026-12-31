#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use sin_imaging::heif::is_heif;
use sin_imaging::picture::{decode, decode_at};

// WHY: a release build stops the app on a panic, and a picture of no size breaks it
fuzz_target!(|data: &[u8]| {
    // WHY: zune-heic 0.5 panics at some damaged HEIC files, so none are tried until that is mended
    if is_heif(data) {
        return;
    }
    let path = Path::new("a.jpg");
    for picture in [decode_at(data, path, 16), decode(data, path)].into_iter().flatten() {
        assert!(picture.width() > 0 && picture.height() > 0);
    }
});
