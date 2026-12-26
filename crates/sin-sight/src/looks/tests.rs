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

#[test]
fn the_pictures_of_copies_are_read_and_remembered() {
    let root = tempfile::tempdir().expect("temp");
    let jpeg = encode_jpeg(&DynamicImage::ImageRgb8(RgbImage::new(9, 9)), 90);
    fs::write(root.path().join("a.jpg"), &jpeg).expect("write");
    fs::write(root.path().join("a.bmp"), b"no picture this tells apart").expect("write");
    let [one, other, gone] = [1, 2, 3].map(|n| ContentHash::from_bytes([n; 32]));
    let photos = [("a.jpg", one), ("a.bmp", other), ("gone.jpg", gone)];
    let photos = photos.map(|(name, content)| (PathBuf::from(name), content));
    let found = pictures(root.path(), &photos, &Cancel::default()).expect("read");
    assert_eq!(found, [(one, sin_engine::picture_hash(&jpeg).expect("hash")), (other, other)]);
    let mut looks = Looks::default();
    looks.see_pictures(found);
    looks.extend([(one, VisualHash::from_bits(5))]);
    looks.save(root.path()).expect("saved");
    assert_eq!(Looks::load(root.path()), looks);
    assert_eq!((looks.pictures().len(), looks.len()), (2, 1));
    let older = looks.text().expect("text").replace(PICTURE, "=");
    fs::write(root.path().join(Looks::FILE), older).expect("write");
    let older = Looks::load(root.path());
    assert_eq!((older.pictures().len(), older.len()), (0, 1), "read by other rules");
}
