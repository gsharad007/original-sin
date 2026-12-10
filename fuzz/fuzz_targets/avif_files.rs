#![no_main]

use libfuzzer_sys::fuzz_target;

// Any bytes read as an AVIF must neither panic nor give a picture of no
// size; a release build stops the app on a panic.
fuzz_target!(|data: &[u8]| {
    if let Some(avif) = sin_avif::decode(data) {
        assert!(avif.picture.width() > 0 && avif.picture.height() > 0);
    }
    std::hint::black_box(sin_avif::is_avif(data));
});
