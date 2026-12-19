use std::fs;

use super::*;
use crate::testing::test_photo;

#[test]
fn photos_read_are_kept_in_the_cache() {
    let cache = tempfile::tempdir().expect("temp");
    let (sign, blank) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
    let mut writing = Writing::default();
    assert!(writing.is_empty() && writing.needs(sign));
    writing.extend([(sign, vec!["fresh".into(), "bread".into()]), (blank, vec![])]);
    writing.save(cache.path()).expect("saved");
    let loaded = Writing::load(cache.path());
    assert_eq!(loaded, writing);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded.words(sign), ["fresh", "bread"]);
    assert!(loaded.words(blank).is_empty() && !loaded.needs(blank));
    assert_eq!(loaded.words(ContentHash::from_bytes([3; 32])), Vec::<String>::new());
    assert!(parse_line("nothex\tbread").is_none(), "a broken line is skipped");
}

/// With the real models, when `SIN_TEXT_FINDER` and `SIN_TEXT_READER`
/// name their files.
#[test]
fn photos_are_read_at_a_size_to_read_signs() {
    let Some(finder) = std::env::var_os("SIN_TEXT_FINDER") else { return };
    let Some(model) = std::env::var_os("SIN_TEXT_READER") else { return };
    let Some(sign) = test_photo("sign.jpg") else { return };
    let (finder, model) = (fs::read(finder).expect("finder"), fs::read(model).expect("reader"));
    let reader = Reader::from_bytes(&finder, &model).expect("loads");
    let root = tempfile::tempdir().expect("root");
    fs::write(root.path().join("a.jpg"), sign).expect("photo");
    let content = ContentHash::from_bytes([7; 32]);
    let photos = vec![("a.jpg".into(), content), ("gone.jpg".into(), content)];
    let read = read_writing(root.path(), &photos, &reader, &Cancel::default(), &|_, _| {});
    let read = read.expect("read");
    assert_eq!(read.len(), 1, "the missing photo is left for next time");
    assert!(read[0].1.contains(&"bakery".to_owned()), "{read:?}");
    let cancel = Cancel::default();
    cancel.request();
    assert!(read_writing(root.path(), &photos, &reader, &cancel, &|_, _| {}).is_err());
}
