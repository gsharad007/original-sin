#![no_main]

use libfuzzer_sys::fuzz_target;

// Any bytes read as a DNG, whole and at a small size, must neither panic
// nor ask for more memory than the file could fill.
fuzz_target!(|data: &[u8]| {
    if let Some(picture) = sin_raw::develop(data, None) {
        assert!(picture.width() > 0 && picture.height() > 0);
        assert!(sin_raw::is_dng(data));
    }
    drop(sin_raw::develop(data, Some(16)));
});
