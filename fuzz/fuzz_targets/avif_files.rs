#![no_main]

use libfuzzer_sys::fuzz_target;

// WHY: a release build stops the app on a panic, and a picture of no size breaks it
fuzz_target!(|data: &[u8]| {
    if let Some(avif) = sin_avif::decode(data) {
        assert!(avif.picture.width() > 0 && avif.picture.height() > 0);
    }
    std::hint::black_box(sin_avif::is_avif(data));
});
