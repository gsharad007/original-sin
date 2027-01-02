//! Photos a phone threw away, which show only among themselves.

use super::*;

const BIN: &str = "2023/.trashed-1744119046-x.jpg";

/// A photo at noon in Paris that is also in a phone's bin, a second later.
fn with_one_thrown_away() -> Catalog {
    let kept = paris();
    let mut binned = kept.clone();
    binned.facts.path = BIN.into();
    binned.facts.camera = Camera::parse("Phone");
    let mut albums = Albums::default();
    albums.add("Trip", [Path::new(BIN)]);
    Catalog::new(vec![kept, binned], albums)
}

#[test]
fn a_photo_thrown_away_shows_among_those_and_nowhere_else() {
    let catalog = with_one_thrown_away();
    let binned = [".trashed-1744119046-x.jpg"];
    assert_eq!(pick_from(&catalog, &Collection::Trashed), binned);
    assert_eq!(pick_from(&catalog, &Collection::Paths(vec![BIN.into()])), binned, "asked by name");
    for collection in [
        Collection::All,
        Collection::Favorites,
        Collection::Folder("2023".into()),
        Collection::Year(2023),
        Collection::Person("Ada".into()),
    ] {
        assert_eq!(pick_from(&catalog, &collection), ["paris.jpg"], "{collection:?}");
    }
    assert_eq!(pick_from(&catalog, &Collection::Album("Trip".into())), Vec::<String>::new());
}

#[test]
fn it_counts_among_those_thrown_away_alone() {
    let catalog = with_one_thrown_away();
    let mut overview = catalog.overview();
    assert_eq!((overview.total, overview.trashed, overview.favorites), (1, 1, 1));
    assert_eq!(overview.cameras, [("Pixel".to_owned(), 1)]);
    catalog.recount(&mut overview, &[]);
    assert_eq!((overview.trashed, overview.favorites), (1, 1));
}

#[test]
fn it_is_in_no_group_until_it_is_put_back() {
    let mut catalog = with_one_thrown_away();
    let at = catalog.find(Path::new(BIN)).expect("there");
    assert_eq!(catalog.copies().groups, Vec::<Vec<usize>>::new());
    assert_eq!(catalog.still_kept(at).map(Entry::name).as_deref(), Some("paris.jpg"));
    let all: Vec<usize> = (0..catalog.len()).collect();
    let back = catalog.put_back(&all);
    assert_eq!(back, [(BIN.into(), "2023/x.jpg".into())]);
    assert_eq!(catalog.relocate(back, &mut Overview::default()).made.len(), 1);
    assert_eq!(catalog.find(Path::new("2023/x.jpg")), Some(at));
    assert_eq!(catalog.copies().groups.len(), 1);
    assert_eq!(catalog.overview().trashed, 0);
}

#[test]
fn one_nothing_else_holds_says_so() {
    let mut other = entry(BIN, None, Meta::default());
    other.facts.content = ContentHash::from_bytes([9; 32]);
    let catalog = Catalog::new(vec![paris(), other], Albums::default());
    let at = catalog.find(Path::new(BIN)).expect("there");
    assert!(catalog.still_kept(at).is_none());
    let all: Vec<usize> = (0..catalog.len()).collect();
    let in_use: Vec<usize> = all.iter().copied().filter(|other| *other != at).collect();
    assert_eq!(catalog.kept_nowhere_else(&in_use), [0_usize; 0]);
    assert_eq!(catalog.kept_nowhere_else(&all), [at], "the other is in use itself");
}

#[test]
fn events_bursts_and_raw_files_go_without_it() {
    let shot = |second: usize, prefix: &str| {
        let when = format!("2023:05:14 10:00:{second:02}");
        let mut shot = entry(&format!("{prefix}{second}.jpg"), Some(&when), Meta::default());
        shot.facts.camera = Camera::parse("Pixel");
        shot
    };
    let burst = |prefix: &str| {
        let shots = (0..30).map(|second| shot(second, prefix)).collect();
        Catalog::new(shots, Albums::default())
    };
    let (kept, binned) = (burst("a"), burst(".trashed-1-a"));
    assert_eq!((kept.bursts().len(), kept.events().len()), (1, 1));
    assert_eq!((binned.bursts().len(), binned.events().len()), (0, 0));
    let pair = |prefix: &str| {
        let files =
            ["jpg", "dng"].map(|end| entry(&format!("{prefix}a.{end}"), None, Meta::default()));
        Catalog::new(files.into(), Albums::default()).stacks().len()
    };
    assert_eq!((pair(""), pair(".trashed-1-")), (1, 0));
}
