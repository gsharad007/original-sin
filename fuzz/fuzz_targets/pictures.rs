#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use sin_imaging::picture::{decode, decode_at};

// WHY: a release build stops the app on a panic, and a picture of no size breaks it
fuzz_target!(|data: &[u8]| {
    let path = Path::new("a.jpg");
    for picture in [decode_at(data, path, 16), decode(data, path)].into_iter().flatten() {
        assert!(picture.width() > 0 && picture.height() > 0);
    }
});
