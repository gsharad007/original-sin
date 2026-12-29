//! Which files are photos.

use std::path::PathBuf;

use sin_core::MediaKind;

#[test]
fn every_listed_extension_is_a_photo_s_and_raw_ones_are_among_them() {
    let all: Vec<&str> = MediaKind::photo_extensions().collect();
    let of = |name: &str| PathBuf::from(format!("a.{name}"));
    assert!(all.iter().all(|name| MediaKind::from_extension(name) == Some(MediaKind::Photo)));
    assert!(["jpg", "heic", "dng", "cr3"].iter().all(|name| all.contains(name)), "{all:?}");
    let raws: Vec<_> = all.iter().skip_while(|name| !MediaKind::is_raw(&of(name))).collect();
    assert!(raws.len() < all.len() && raws.iter().all(|name| MediaKind::is_raw(&of(name))));
}
