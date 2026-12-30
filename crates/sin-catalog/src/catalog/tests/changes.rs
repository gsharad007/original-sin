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
