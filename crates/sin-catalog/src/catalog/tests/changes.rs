//! Photos come, go, move and change their dates and places in every order;
//! what is found and counted along the way is what a fresh look finds.

use super::*;

/// Numbers that look random, the same for each run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        usize::try_from(self.0 >> 40).expect("fits") % sides
    }

    fn pick<'a>(&mut self, words: &[&'a str]) -> &'a str {
        words[self.roll(words.len())]
    }
}

/// A photo or video that is likely to be a copy of another, one of its burst
/// or kept with it.
fn made(dice: &mut Dice, name: usize) -> Entry {
    let kind = dice.pick(&["jpg", "jpg", "jpg", "dng", "mov"]);
    let folder = dice.pick(&["one", "one/two", "three", ""]);
    let trashed = if dice.roll(9) == 0 { ".trashed-1700000000-" } else { "" };
    let path = Path::new(folder).join(format!("{trashed}{}.{kind}", name / 3));
    let when = format!("2024:0{}:1{} 10:00:0{}", 1 + dice.roll(2), dice.roll(9), dice.roll(5));
    let mut meta = Meta { favorite: dice.roll(2) == 0, ..Meta::default() };
    meta.tags.extend(Tag::parse(dice.pick(&["sea", "sea/shells", "Town"])));
    let mut entry = entry(&path.to_string_lossy(), Some(&when), meta);
    entry.facts.kind = MediaKind::from_extension(kind).expect("a kind");
    entry.facts.content =
        ContentHash::from_bytes([u8::try_from(dice.roll(40)).expect("small"); 32]);
    entry.facts.visual = Some(VisualHash::from_bits([0, 1, u64::MAX, 0xFF00][dice.roll(4)]));
    entry.facts.camera = Camera::parse(dice.pick(&["Pixel", "canon", "PIXEL"]));
    entry.facts.fraction = None;
    entry.things = vec![dice.pick(&["dog", "Cat"]).to_owned()];
    entry
}

/// One change to the photos, and the counts brought up to date after it.
fn change(catalog: &mut Catalog, overview: &mut Overview, dice: &mut Dice, turn: usize) {
    let at = dice.roll(catalog.len());
    let path = catalog.entries()[at].path().to_path_buf();
    match dice.roll(6) {
        0 | 1 => {
            let more = catalog.entries()[dice.roll(catalog.len())].path().to_path_buf();
            let gone: Vec<Entry> =
                catalog.remove(&[path, more]).into_iter().map(|(entry, _)| entry).collect();
            catalog.count_change(overview, (&gone, &[]));
        }
        2 => {
            let added = catalog.add_copy(at).expect("a copy");
            catalog.count_change(overview, (&[], &[catalog.entries()[added].clone()]));
        }
        3 => {
            let few = if dice.roll(5) == 0 { catalog.len() } else { 1 + dice.roll(3) };
            let folder = Path::new(dice.pick(&["one", "four"]));
            let named = |(n, at): (usize, usize)| {
                let from = catalog.entries()[(at + n) % catalog.len()].path().to_path_buf();
                (from, folder.join(format!("{turn} {}.jpg", n / 2)))
            };
            let moves = (0..few).zip(std::iter::repeat(at)).map(named).collect();
            let made = catalog.relocate(moves, overview).made;
            assert_ne!(made, []);
        }
        4 => {
            let taken = crate::when::said(&format!("2024-01-1{} 10:00", dice.roll(9)));
            let changed = catalog.apply(&[at], &Edit::Taken(taken));
            catalog.recount(overview, &changed);
        }
        _ => {
            let place = Place::try_new(f64::from(u8::try_from(dice.roll(60)).unwrap()), 2.0, None);
            let changed = catalog.apply(&[at], &Edit::Place(place));
            catalog.name_places_of([at], &Gazetteer::from_text("Paris\tFrance\t48.85\t2.35\n"));
            catalog.recount(overview, &changed);
        }
    }
}

/// The counts, with the cameras in lower case: which of its spellings a
/// camera is shown by hangs on the photo first counted.
fn told(mut overview: Overview) -> Overview {
    for (camera, _) in &mut overview.cameras {
        *camera = camera.to_lowercase();
    }
    overview
}

/// The groups of copies, ranked again: a change leaves the order they had.
fn copies(catalog: &mut Catalog) -> Vec<Vec<usize>> {
    catalog.rank_copies();
    catalog.copies().groups.clone()
}

#[test]
fn what_is_found_along_the_way_is_what_a_fresh_look_finds() {
    for seed in 0..12 {
        let mut dice = Dice(seed);
        let photos = (0..90).map(|name| made(&mut dice, name)).collect::<Vec<_>>();
        let photos = photos.into_iter().map(|entry| (entry.path().to_path_buf(), entry));
        let photos: std::collections::BTreeMap<_, _> = photos.collect();
        let mut catalog = Catalog::new(photos.into_values().collect(), Albums::default());
        let mut overview = catalog.overview();
        drop((copies(&mut catalog), catalog.stacks().len()));
        for turn in 0..40 {
            change(&mut catalog, &mut overview, &mut dice, turn);
            let mut fresh = catalog.clone();
            fresh.forget_found();
            let when = format!("seed {seed}, turn {turn}");
            assert_eq!(catalog.stacks(), fresh.stacks(), "{when}");
            assert_eq!(catalog.bursts(), fresh.bursts(), "{when}");
            assert_eq!(copies(&mut catalog), copies(&mut fresh), "{when}");
            assert_eq!(told(overview.clone()), told(fresh.overview()), "{when}");
            for (at, entry) in catalog.entries().iter().enumerate() {
                assert_eq!(catalog.find_copy(entry.path(), entry.copy), Some(at), "{when}");
            }
        }
    }
}

#[test]
fn photos_nothing_is_said_of_hold_that_nothing_once() {
    let photos = ["a.jpg", "b.jpg"].map(|path| entry(path, None, Meta::default()));
    let mut catalog = Catalog::new(photos.into(), Albums::default());
    let place = |catalog: &Catalog, at: usize| &raw const *catalog.entries()[at].meta;
    assert_eq!(place(&catalog, 0), place(&catalog, 1));
    let changed = catalog.apply(&[0, 1], &Edit::Favorite(true));
    assert_eq!(changed.len(), 2);
    assert_eq!(place(&catalog, 0), place(&catalog, 1), "and what is said of them all, once");
}

#[test]
fn counts_of_some_photos_and_of_the_others_make_those_of_all() {
    let mut blurry = paris();
    blurry.facts.path = "2023/again.jpg".into();
    blurry.quality = Some(Quality { sharpness: 0, faces: 1, eyes_closed: 1 });
    let mut trashed = paris();
    trashed.facts.path = ".trashed-1744119046-x.jpg".into();
    let entries = [catalog().entries(), &[blurry, trashed]].concat();
    let counts = |times: usize| {
        let mut counts = counts::Counts::default();
        entries.iter().cycle().take(times * entries.len()).for_each(|entry| counts.take(entry));
        counts
    };
    let [some, others, all] = [1, 1, 2].map(counts);
    let all = all.finish(&Albums::default());
    assert_eq!(some.with(others).finish(&Albums::default()), all);
    assert_eq!((all.total, all.favorites, all.blurry, all.undated), (10, 4, 2, 2));
    assert_eq!((&*all.countries[0].name, all.countries[0].count), ("France", 4));
}

#[test]
fn only_a_change_to_most_photos_counts_them_all_again() {
    let catalog = catalog();
    let told = Overview { total: 99, ..catalog.overview() };
    let entries = catalog.entries().to_vec();
    let total_after = |changed: usize| {
        let (mut by_photos, mut by_words) = (told.clone(), told.clone());
        catalog.count_change(&mut by_photos, (&entries[..changed], &entries[..changed]));
        let said = |at: usize| (at, entries[at].meta.clone());
        catalog.recount(&mut by_words, &(0..changed).map(said).collect::<Vec<_>>());
        [by_photos.total, by_words.total]
    };
    assert_eq!([1, 2, 3].map(total_after), [[99, 99], [99, 99], [4, 4]]);
}

#[test]
fn letting_go_of_a_library_does_not_wait_until_it_is_freed() {
    let catalog = catalog();
    let mut said = catalog.entries()[0].meta.clone();
    let place = |said: &Meta| (&raw const *said).addr();
    let shared = place(&said);
    let one_thread = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("a pool");
    one_thread.install(move || {
        catalog.let_go();
        said.favorite = true;
        assert_ne!(place(&said), shared, "the library still holds what is said of it");
    });
}
