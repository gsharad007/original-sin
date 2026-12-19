use std::fs;

use image::{DynamicImage, Rgb, RgbImage};

use super::*;
use sin_imaging::picture::encode_jpeg;

#[test]
fn hashes_are_worked_out_and_remembered() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let ramp = RgbImage::from_fn(90, 60, |x, _| Rgb([u8::try_from(x * 2).unwrap_or(255); 3]));
    fs::write(root.path().join("a.jpg"), encode_jpeg(&DynamicImage::ImageRgb8(ramp), 90))
        .expect("write");
    let content = ContentHash::from_bytes([3; 32]);
    let photos = [
        (PathBuf::from("a.jpg"), content),
        (PathBuf::from("gone.jpg"), ContentHash::from_bytes([4; 32])),
    ];
    let found = analyse(root.path(), &photos, Some(cache.path()), &Cancel::default(), &|_, _| {})
        .expect("done");
    assert_eq!(found.len(), 1);
    let mut looks = Looks::default();
    looks.extend(found);
    looks.save(cache.path()).expect("save");
    let back = Looks::load(cache.path());
    assert_eq!(back, looks);
    assert!(back.get(content).is_some() && back.len() == 1 && !back.is_empty());
}

#[test]
fn a_cancelled_analysis_stops_and_junk_lines_are_skipped() {
    let root = tempfile::tempdir().expect("temp");
    let cancel = Cancel::default();
    cancel.request();
    let photos = [(PathBuf::from("a.jpg"), ContentHash::from_bytes([1; 32]))];
    assert!(analyse(root.path(), &photos, None, &cancel, &|_, _| {}).is_err());
    fs::write(root.path().join(Looks::FILE), "junk\nzz\tyy\n").expect("write");
    assert!(Looks::load(root.path()).is_empty());
}
