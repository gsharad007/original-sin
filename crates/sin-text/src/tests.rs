use super::*;

#[test]
fn rubbish_is_not_a_model() {
    assert!(Reader::from_bytes(b"not a model", b"nor this").is_err());
}

#[test]
fn a_box_is_cut_from_a_picture() {
    let picture =
        GrayImage::from_fn(10, 10, |x, y| image::Luma([u8::try_from(x + 10 * y).unwrap_or(0)]));
    let area = Area { left: 2, top: 3, right: 5, bottom: 7 };
    let piece = cut(&picture, area);
    assert_eq!(piece.dimensions(), (3, 4));
    assert_eq!(piece.get_pixel(0, 0)[0], 32);
}

#[test]
fn errors_say_what_went_wrong() {
    let error = Error("the finder gave nothing".into());
    assert_eq!(error.to_string(), "the finder gave nothing");
}

/// The real models, when `SIN_TEXT_FINDER` and `SIN_TEXT_READER` name
/// their files. CI downloads them; without them the test has nothing to
/// check.
fn models() -> Option<Reader> {
    let finder = std::env::var_os("SIN_TEXT_FINDER")?;
    let reader = std::env::var_os("SIN_TEXT_READER")?;
    let finder = std::fs::read(finder).expect("SIN_TEXT_FINDER names a readable file");
    let reader = std::fs::read(reader).expect("SIN_TEXT_READER names a readable file");
    Some(Reader::from_bytes(&finder, &reader).expect("the models load"))
}

fn fixture(name: &str) -> RgbImage {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    image::open(path).expect("fixture").to_rgb8()
}

#[test]
fn the_real_models_read_a_sign_in_a_photo() {
    let Some(reader) = models() else { return };
    let words = reader.read(&fixture("sign.jpg")).expect("read");
    for word in ["fresh", "bread", "bakery", "1987"] {
        assert!(words.iter().any(|read| read == word), "{word} in {words:?}");
    }
    let plain =
        image::open(format!("{}/../sin-faces/tests/fixtures/pair.jpg", env!("CARGO_MANIFEST_DIR")));
    let plain = reader.read(&plain.expect("fixture").to_rgb8()).expect("read");
    assert!(plain.len() <= 2, "a photo with no writing reads as little: {plain:?}");
    assert_eq!(reader.read(&RgbImage::new(0, 0)).expect("read"), Vec::<String>::new());
}
