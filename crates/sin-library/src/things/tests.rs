use std::fs;

use super::*;

const ASTRONAUT: &[u8] = include_bytes!("../../../sin-faces/tests/fixtures/astronaut.jpg");

fn seen(word: &str, sure: u8) -> Seen {
    Seen { word: word.into(), sure }
}

#[test]
fn named_photos_are_kept_in_the_cache() {
    let cache = tempfile::tempdir().expect("temp");
    let (dog, blank) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
    let mut things = Things::default();
    assert!(things.is_empty() && things.needs(dog));
    things.extend([(dog, vec![seen("dog", 91), seen("golden retriever", 80)]), (blank, vec![])]);
    assert!(things.forget(blank, "sunset").is_some());
    things.save(cache.path()).expect("saved");
    let loaded = Things::load(cache.path());
    assert_eq!(loaded, things);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded.words(dog), ["dog", "golden retriever"]);
    assert!(loaded.words_and(blank, ["sunset"]).is_empty() && !loaded.needs(blank));
    assert_eq!(loaded.words(ContentHash::from_bytes([3; 32])), Vec::<String>::new());
}

#[test]
fn a_wrong_word_is_forgotten_and_stays_forgotten() {
    let (dog, cat) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
    let mut things = Things::default();
    things.extend([(dog, vec![seen("dog", 91), seen("sofa", 40)])]);
    let newer = things.clone();
    let before = things.forget(dog, "sofa").expect("it was not off");
    assert_eq!((before.len(), things.words(dog)), (0, vec!["dog".to_owned()]));
    assert!(things.forget(dog, "sofa").is_none(), "already off");
    assert!(things.needs(cat) && things.forget(cat, "baby").is_some());
    assert!(things.needs(cat), "taking a word off is not naming");
    let mut newer = newer;
    newer.extend([(cat, vec![seen("cat", 90), seen("baby", 50)])]);
    assert!(things.take(newer), "the newer search had the words still on");
    assert_eq!(
        (things.words(dog), things.words(cat)),
        (vec!["dog".to_owned()], vec!["cat".to_owned()])
    );
    assert_eq!(things.put_off(dog, before), ["sofa"]);
    assert_eq!(things.words(dog), ["dog", "sofa"]);
    assert!(!things.clone().take(things.clone()));
}

#[test]
fn words_from_elsewhere_come_after_the_models_once_each_and_can_be_taken_off() {
    let dog = ContentHash::from_bytes([1; 32]);
    let mut things = Things::default();
    things.extend([(dog, vec![seen("dog", 91), seen("snow", 40)])]);
    assert_eq!(things.words_and(dog, ["snow", "people", "snow"]), ["dog", "snow", "people"]);
    drop(things.forget(dog, "people"));
    assert_eq!(things.words_and(dog, ["people", "sunset"]), ["dog", "snow", "sunset"]);
    assert_eq!(things.put_off(dog, Vec::new()), ["people"]);
    assert_eq!(things, {
        let mut fresh = Things::default();
        fresh.extend([(dog, vec![seen("dog", 91), seen("snow", 40)])]);
        fresh
    });
}

#[test]
fn broken_lines_are_skipped() {
    let lines = ["nothex\tdog=1", &format!("{}\tdog=300", ContentHash::from_bytes([1; 32]))];
    assert!(lines.iter().all(|line| parse_line(line).is_none()));
    assert!(parse_seen("=40").is_none() && parse_seen("dog").is_none());
    assert_eq!(parse_seen("a=b=7"), Some(seen("a=b", 7)));
    let blank = ContentHash::from_bytes([1; 32]);
    assert!(parse_off("nothex\tdog").is_none() && parse_off(&format!("-{blank}")).is_none());
    assert_eq!(parse_off(&format!("-{blank}\tsofa")), Some((blank, vec!["sofa".into()])));
}

/// With the real model, when `SIN_THINGS_MODEL` names its file.
#[test]
fn photos_are_named_from_their_thumbnails() {
    let Some(model) = std::env::var_os("SIN_THINGS_MODEL") else { return };
    let namer = Namer::from_bytes(&fs::read(model).expect("model")).expect("loads");
    let (root, cache) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
    fs::write(root.path().join("a.jpg"), ASTRONAUT).expect("photo");
    // WHY: the missing photo has its own hash, or the other's cached thumbnail could stand in
    let (content, gone) = (ContentHash::from_bytes([7; 32]), ContentHash::from_bytes([8; 32]));
    let photos = vec![("a.jpg".into(), content), ("gone.jpg".into(), gone)];
    let found = find_things(
        root.path(),
        &photos,
        (&namer, Some(cache.path())),
        &Cancel::default(),
        &|_, _| {},
    );
    let found = found.expect("named");
    assert_eq!(found.len(), 1, "the missing photo is left for next time");
    assert_eq!(found[0].1[0].word, "space shuttle");
    let cancel = Cancel::default();
    cancel.request();
    assert!(find_things(root.path(), &photos, (&namer, None), &cancel, &|_, _| {}).is_err());
}
