use super::*;

fn alike_photos() -> Catalog {
    let shot = |(n, (path, when)): (u8, (&str, &str))| {
        let mut photo = entry(path, Some(when), Meta::default());
        photo.facts.content = ContentHash::from_bytes([100 + n; 32]);
        photo
    };
    let mut photos: Vec<Entry> = (0u8..).zip(ALIKE).map(shot).collect();
    for photo in &mut photos[..2] {
        photo.facts.camera = Camera::parse("Pixel");
    }
    photos[2].facts.visual = Some(VisualHash::from_bits(0b1111));
    photos[3].facts.visual = Some(VisualHash::from_bits(0b1110));
    photos[4].facts.visual = Some(VisualHash::from_bits(u64::MAX));
    photos[5].facts.visual = Some(VisualHash::from_bits(u64::MAX));
    photos[7].facts.content = photos[6].facts.content;
    Catalog::new(photos, Albums::default())
}

#[test]
fn highlights_take_one_of_each_copy_burst_and_look_alike_taken_near_in_time() {
    let catalog = alike_photos();
    let all: Vec<usize> = (0..catalog.len()).collect();
    let mut sets: Vec<Vec<String>> =
        catalog.alike_among(&all).iter().map(|set| names(&catalog, set)).collect();
    sets.sort();
    assert_eq!(sets, [["a1.jpg", "a2.jpg"], ["b1.jpg", "b22.jpg"], ["d1.jpg", "d22.jpg"]]);
    assert_eq!(catalog.highlights(&all).len(), 5);
}

#[test]
fn photos_near_in_time_all_come_unless_one_camera_or_a_model_says_they_are_alike() {
    let shot = |(path, at, camera): (&str, &str, &str)| {
        let mut entry = entry(path, Some(&format!("2024:05:01 {at}")), Meta::default());
        entry.facts.camera = Camera::parse(camera);
        entry
    };
    let shots = [
        ("a.jpg", "10:00:00", "Pixel"),
        ("bb.jpg", "10:00:01", "Canon"),
        ("ccc.jpg", "10:00:02", ""),
        ("dddd.jpg", "10:00:03", ""),
        ("eeeee.jpg", "10:05:00", "Pixel"),
    ];
    let mut catalog = Catalog::new(shots.map(shot).into(), Albums::default());
    let all: Vec<usize> = (0..catalog.len()).collect();
    assert_eq!(catalog.alike_among(&all), Vec::<Vec<usize>>::new());
    let first = [0, 1].map(|at| catalog.entries()[at].facts.content);
    catalog.liken(Some, |one, other| first.contains(one) && first.contains(other));
    assert_eq!(catalog.alike_among(&all), [[0, 1]]);
}

#[test]
fn duplicates_group_identical_and_alike_photos() {
    let twin = |(path, bits): (&str, Option<u64>)| {
        let mut e = entry(path, None, Meta::default());
        e.facts.visual = bits.map(VisualHash::from_bits);
        e
    };
    let twins = [
        ("a/1.jpg", Some(0)),
        ("b/1.jpg", None),
        ("c/22.jpg", Some(1)),
        ("d/333.jpg", Some(u64::MAX)),
    ];
    let catalog = Catalog::new(twins.map(twin).into(), Albums::default());
    assert_eq!(catalog.copies().groups.len(), 1);
    let found = names(
        &catalog,
        &catalog.select(&Collection::Duplicates, &Query::default(), Sort::default()),
    );
    assert_eq!(found.len(), 3);
    assert!(!found.contains(&"333.jpg".to_owned()));
}

/// Two photos five minutes apart, one two hours later, a video, a raw
/// file and its JPEG, and a virtual copy.
fn shot_again() -> Catalog {
    let at = |path: &str, when: &str| entry(path, Some(when), Meta::default());
    let mut video = at("videos/clip.mp4", "2024:05:01 10:01:00");
    video.facts.kind = MediaKind::Video;
    let entries = vec![
        at("a.jpg", "2024:05:01 10:00:00"),
        at("bb.jpg", "2024:05:01 10:05:00"),
        at("much-later.jpg", "2024:05:01 12:00:00"),
        video,
        at("s/IMG.CR2", "2024:05:01 13:00:00"),
        at("s/IMG.JPEG", "2024:05:01 13:00:00"),
    ];
    let mut catalog = Catalog::new(entries, Albums::default());
    catalog.add_copy(0).expect("a copy");
    catalog
}

#[test]
fn photos_a_model_finds_alike_join_the_look_alikes_when_taken_soon_after() {
    let mut catalog = shot_again();
    let duplicates = |catalog: &Catalog| {
        let all = catalog.select(&Collection::Duplicates, &Query::default(), Sort::default());
        names(catalog, &all)
    };
    assert!(!catalog.is_likened());
    catalog.liken(|_| Some(()), |(), ()| false);
    assert_eq!(duplicates(&catalog), Vec::<String>::new());
    catalog.liken(|_| None::<()>, |(), ()| true);
    assert_eq!(duplicates(&catalog), Vec::<String>::new(), "nothing looked at");
    catalog.liken(|_| Some(()), |(), ()| true);
    assert_eq!(duplicates(&catalog), ["bb.jpg", "a.jpg"], "the best first");
    catalog.liken(|_| Some(()), |(), ()| false);
    assert_eq!(duplicates(&catalog), Vec::<String>::new(), "no longer alike");
    catalog.liken(|_| Some(()), |(), ()| true);
    assert_eq!(duplicates(&catalog).len(), 2);
    catalog.forget_likeness();
    assert!(!catalog.is_likened() && duplicates(&catalog).is_empty());
}

#[test]
fn blurry_photos_shut_eyes_and_bursts_are_collections() {
    let mut catalog = catalog();
    let judged = |sharpness, eyes_closed| Some(Quality { sharpness, faces: 1, eyes_closed });
    let soft = ContentHash::from_bytes([u8::try_from("2019/old.jpg".len()).unwrap_or(0); 32]);
    catalog.judge(|content| if content == soft { judged(3, 1) } else { judged(80, 0) });
    assert_eq!(pick_from(&catalog, &Collection::Blurry), ["old.jpg"]);
    assert_eq!(pick_from(&catalog, &Collection::ClosedEyes), ["old.jpg"]);
    let overview = catalog.overview();
    assert_eq!((overview.blurry, overview.closed_eyes, overview.in_bursts), (1, 1, 0));
    assert_eq!(pick_from(&catalog, &Collection::Bursts), Vec::<String>::new());
}

#[test]
fn bursts_are_kept_together_with_their_best() {
    let shot = |path: &str, second: &str| {
        let mut entry = entry(path, Some(&format!("2024:05:01 10:00:{second}")), Meta::default());
        entry.facts.camera = Camera::parse("pixel");
        entry
    };
    let judged = |mut shot: Entry, sharpness| {
        shot.quality = Some(Quality { sharpness, faces: 0, eyes_closed: 0 });
        shot
    };
    let (dull, sharp) = (judged(shot("c1.jpg", "40"), 20), judged(shot("d2.jpg", "41"), 90));
    let shots = vec![dull, sharp, shot("a3.jpg", "00"), judged(shot("b44.jpg", "01"), 90)];
    let catalog = Catalog::new(shots, Albums::default());
    let sort = Sort { key: SortKey::Name, descending: true };
    let chosen = catalog.select(&Collection::Bursts, &Query::default(), sort);
    assert_eq!(names(&catalog, &chosen), ["b44.jpg", "a3.jpg", "d2.jpg", "c1.jpg"]);
    assert_eq!(catalog.overview().in_bursts, 4);
    let best = catalog.best_of_bursts(false);
    assert!(best.iter().all(|at| *at > 1), "not by its place: {best:?}");
    let best: Vec<_> = best.iter().map(|&at| catalog.entries()[at].name()).collect();
    assert_eq!(best, ["d2.jpg"], "the other burst is still to be judged");
}

#[test]
fn looks_learned_later_find_look_alikes() {
    let entries =
        vec![entry("a.jpg", None, Meta::default()), entry("bb.jpg", None, Meta::default())];
    let mut catalog = Catalog::new(entries, Albums::default());
    assert!(catalog.duplicates().is_empty());
    let found: HashMap<_, _> = catalog
        .entries()
        .iter()
        .map(|e| (e.facts.content, VisualHash::from_bits(0x00FF_00FF_00FF_00FF)))
        .collect();
    assert_eq!(catalog.learn_looks(&found), 2);
    assert_eq!(catalog.learn_looks(&found), 0);
    assert_eq!(catalog.duplicates().len(), 2);
}
