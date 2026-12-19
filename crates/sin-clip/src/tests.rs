use std::path::PathBuf;

use super::*;

#[test]
fn a_picture_becomes_three_centred_planes_of_its_middle() {
    let wide = RgbImage::from_fn(60, 20, |x, _| {
        if (10..50).contains(&x) { image::Rgb([123, 117, 104]) } else { image::Rgb([255, 0, 0]) }
    });
    let planes = planes(&wide, 8);
    assert_eq!(planes.len(), 3 * 8 * 8);
    assert!(planes.iter().all(|v| v.abs() < 0.05), "only the grey middle is kept: {planes:?}");
}

#[test]
fn likeness_is_the_dot_product_of_unit_points() {
    assert!((likeness(&[0.6, 0.8], &[0.6, 0.8]) - 1.0).abs() < 1e-6);
    assert!(likeness(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
}

#[test]
fn a_missing_or_foreign_file_is_not_a_model() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let why = |name: &str| Seer::open(&folder.join(name)).err().map(|error| error.to_string());
    assert!(why("no such file").is_some_and(|why| why.contains("could not be read")));
    assert!(why("Cargo.toml").is_some());
}

/// The real model and vocabulary, when `SIN_CLIP_MODEL` and
/// `SIN_CLIP_VOCABULARY` name their files. CI downloads them; without
/// them the test has nothing to check.
fn real() -> Option<(Seer, Reader)> {
    let model = PathBuf::from(std::env::var_os("SIN_CLIP_MODEL")?);
    let vocabulary = std::fs::read(std::env::var_os("SIN_CLIP_VOCABULARY")?).expect("vocabulary");
    Some((Seer::open(&model).expect("pictures"), Reader::open(&model, &vocabulary).expect("text")))
}

/// One of the test photos, or `None` when `SIN_TEST_PHOTOS` is not set.
fn photo(name: &str) -> Option<RgbImage> {
    Some(image::open(sin_fixtures::photo(name)?).expect("test photo").to_rgb8())
}

/// The descriptions, best match first, for each picture.
fn ranked(seer: &Seer, reader: &Reader, pictures: &[RgbImage], texts: &[&str]) -> Vec<Vec<usize>> {
    let read: Vec<Vec<f32>> = texts.iter().map(|text| reader.read(text)).collect();
    seer.see(pictures)
        .iter()
        .map(|seen| {
            let mut order: Vec<usize> = (0..texts.len()).collect();
            order.sort_by(|a, b| likeness(seen, &read[*b]).total_cmp(&likeness(seen, &read[*a])));
            order
        })
        .collect()
}

#[test]
fn the_real_model_matches_photos_with_their_descriptions() {
    let Some((seer, reader)) = real() else { return };
    let texts = [
        "an astronaut in a spacesuit",
        "two men in suits",
        "a bowl of fruit on a table",
        "a dog running on a beach",
    ];
    let (Some(astronaut), Some(pair)) = (photo("astronaut.jpg"), photo("pair.jpg")) else { return };
    let pictures = [astronaut, pair];
    let ranked = ranked(&seer, &reader, &pictures, &texts);
    assert_eq!(ranked[0][0], 0, "the astronaut: {ranked:?}");
    assert_eq!(ranked[1][0], 1, "the pair: {ranked:?}");
    let alone = seer.see(&pictures[..1]);
    let together = seer.see(&pictures);
    assert!(likeness(&alone[0], &together[0]) > 0.9999, "pictures are seen one by one");
}
