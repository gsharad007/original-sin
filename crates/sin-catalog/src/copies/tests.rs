use std::path::PathBuf;

use sin_core::{
    Camera, ContentHash, Dimensions, Facts, Fraction, LocalSecond, MediaKind, VisualHash,
};

use super::*;
use crate::meta::{Edit, Flag, Rating, Rotation, Tag};
use crate::{Albums, Catalog, Collection, Entry, Likeness, Meta, Query, Sort};

const BEACH: u64 = 0xF0F0_1234_ABCD_0042;

/// A photo of the beach, 4,000 by 3,000 pixels, at one moment.
fn beach(name: &str, content: u8) -> Entry {
    let content = ContentHash::from_bytes([content; 32]);
    let mut facts = Facts::bare(PathBuf::from(name), MediaKind::Photo, content);
    facts.visual = Some(VisualHash::from_bits(BEACH));
    facts.shape = Dimensions::try_new(4000, 3000);
    facts.camera = Camera::parse("Pixel");
    facts.local = Some(LocalSecond::from_unix(1_714_557_600));
    facts.fraction = Some(Fraction::from_thousandths(250));
    facts.bytes = 4_000_000;
    Entry::new(facts, Meta::default())
}

/// The photo with some of what was read from it changed.
fn but(mut entry: Entry, change: impl FnOnce(&mut Facts)) -> Entry {
    change(&mut entry.facts);
    entry
}

fn looks_by(facts: &mut Facts, bits: u64) {
    facts.visual = Some(VisualHash::from_bits(BEACH ^ bits));
}

/// Each photo of each group with what it is, the best first.
fn told(catalog: &Catalog) -> Vec<Vec<(String, Option<Kin>)>> {
    let copies = catalog.copies();
    let one = |&at: &usize| {
        let name = catalog.get(at).map(Entry::name).unwrap_or_default();
        (name, copies.kin.get(&at).map(|(kin, _)| *kin))
    };
    copies.groups.iter().map(|group| group.iter().map(one).collect()).collect()
}

fn kin_of(other: Entry) -> Option<Kin> {
    let catalog = Catalog::new(vec![beach("best.jpg", 1), other], Albums::default());
    told(&catalog).first().and_then(|group| group.last()).and_then(|(_, kin)| *kin)
}

#[test]
fn each_copy_is_told_by_what_it_is_to_the_best() {
    let small = Dimensions::try_new(1000, 750);
    let square = Dimensions::try_new(3000, 3000);
    let smaller = |bits| but(beach("b.jpg", 2), |f| (f.shape, f.bytes) = (small, bits));
    let resaved = but(beach("b.jpg", 2), |f| f.bytes = 900_000);
    assert_eq!(kin_of(but(beach("b.jpg", 1), |f| f.bytes = 1)), Some(Kin::Same));
    assert_eq!(kin_of(smaller(90_000)), Some(Kin::Smaller));
    assert_eq!(kin_of(resaved.clone()), Some(Kin::Resaved));
    assert_eq!(kin_of(but(resaved.clone(), |f| looks_by(f, 0xFFFF))), Some(Kin::Edited));
    assert_eq!(kin_of(but(resaved.clone(), |f| f.shape = square)), Some(Kin::Edited));
    let frame = but(resaved, |f| f.fraction = Some(Fraction::from_thousandths(500)));
    assert_eq!(kin_of(frame.clone()), Some(Kin::Alike), "another frame of a burst");
    assert_eq!(kin_of(but(frame, |f| looks_by(f, 0x7F))), None);
    let undated = but(smaller(9), |f| (f.local, f.camera) = (None, None));
    assert_eq!(kin_of(undated), Some(Kin::Alike), "it may be, but does not say so");
}

#[test]
fn one_with_the_cameras_details_is_better_than_a_bigger_one_without() {
    let plain = but(beach("b.jpg", 1), |f| (f.camera, f.bytes) = (None, 9_000_000));
    let shot = but(beach("a.jpg", 2), |f| f.fraction = None);
    let mut catalog = Catalog::new(vec![plain, shot], Albums::default());
    catalog.set_likeness(Likeness::Loose);
    let names: Vec<_> = told(&catalog).concat().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["a.jpg", "b.jpg"]);
}

#[test]
fn how_alike_photos_must_be_is_chosen() {
    let frame = |name, content, bits| {
        but(beach(name, content), |f| {
            f.fraction = None;
            looks_by(f, bits);
        })
    };
    let photos = vec![
        frame("a.jpg", 1, 0),
        frame("b.jpg", 2, 0x3),
        frame("c.jpg", 3, 0x3F),
        frame("d.jpg", 4, 0x3FF),
    ];
    let mut catalog = Catalog::new(photos, Albums::default());
    let shown = |catalog: &Catalog| {
        let copies = catalog.select(&Collection::Duplicates, &Query::default(), Sort::default());
        let names = copies.iter().filter_map(|&at| catalog.get(at)).map(Entry::name);
        names.map(|name| name.replace(".jpg", "")).collect::<Vec<_>>().concat()
    };
    for (likeness, wanted) in Likeness::ALL.into_iter().zip(["", "ab", "abcd", "abcd"]) {
        catalog.set_likeness(likeness);
        assert_eq!(shown(&catalog), wanted, "{likeness:?}");
    }
    assert!(Likeness::Loose.takes_scenes() && !Likeness::Close.takes_scenes());
}

#[test]
fn a_copy_with_other_details_is_told_once_its_picture_was_read() {
    let other = but(beach("b.png", 2), |f| (f.fraction, f.bytes) = (None, 3_999_000));
    let mut catalog = Catalog::new(vec![beach("a.jpg", 1), other], Albums::default());
    assert_eq!(told(&catalog)[0][1].1, Some(Kin::Alike));
    let asked: Vec<ContentHash> = catalog.unsure_pictures().iter().map(|(_, c)| *c).collect();
    let picture = ContentHash::from_bytes([9; 32]);
    assert_eq!(asked, [1, 2].map(|n| ContentHash::from_bytes([n; 32])));
    catalog.learn_pictures(asked.into_iter().map(|content| (content, picture)));
    assert_eq!(told(&catalog)[0][1].1, Some(Kin::Details));
    assert_eq!(catalog.unsure_pictures(), []);
    catalog.set_likeness(Likeness::Exact);
    assert_eq!(told(&catalog).len(), 1, "it is known to be the same picture");
}

#[test]
fn the_raw_file_kept_with_a_photo_is_no_copy_of_it() {
    let photos = vec![beach("a.jpg", 1), beach("a.dng", 2)];
    assert_eq!(told(&Catalog::new(photos, Albums::default())), Vec::<Vec<_>>::new());
}

#[test]
fn spare_copies_are_rejected_and_what_was_said_of_them_goes_to_the_best() {
    let said = |entry: Entry, edits: &[Edit]| {
        let meta = edits.iter().fold(entry.meta.clone(), |meta, edit| edit.applied(&meta).into());
        Entry { meta, ..entry }
    };
    let tag = Edit::AddTag(Tag::parse("sea").expect("tag"));
    let stars = Edit::Rate(Rating::new(4).expect("stars"));
    let photos = vec![
        said(beach("best.jpg", 1), &[Edit::Flag(Flag::Picked)]),
        said(beach("copy.jpg", 1), &[tag, stars]),
        said(beach("kept.jpg", 1), &[Edit::Flag(Flag::Picked)]),
        but(beach("small.jpg", 2), |f| f.shape = Dimensions::try_new(400, 300)),
    ];
    let mut albums = Albums::default();
    albums.add("Summer", [Path::new("copy.jpg")]);
    let mut catalog = Catalog::new(photos, albums);
    let find = |catalog: &Catalog, name: &str| catalog.find(Path::new(name)).expect("photo");
    let (best, copy) = (find(&catalog, "best.jpg"), find(&catalog, "copy.jpg"));
    assert_eq!(catalog.spares(|_| true), [(copy, best)], "one picked, one only smaller");
    let before = catalog.reject_spares(catalog.spares(|_| true));
    assert_eq!(before.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [copy, best]);
    let meta = catalog.get(best).expect("best").meta.clone();
    assert_eq!((meta.rating.stars(), meta.tags.len(), meta.flag), (4, 1, Flag::Picked));
    assert!(catalog.albums.contains("Summer", Path::new("best.jpg")));
    assert_eq!(catalog.get(copy).expect("copy").meta.flag, Flag::Rejected);
    assert_eq!(catalog.spares(|_| true), []);
}

#[test]
fn a_copy_is_spare_only_if_both_are_there_and_turned_alike() {
    let photos = vec![beach("best.jpg", 1), beach("copy.jpg", 1)];
    let mut catalog = Catalog::new(photos, Albums::default());
    let spares = catalog.spares(|_| true);
    assert_eq!(spares.len(), 1);
    for away in ["best.jpg", "copy.jpg"] {
        assert_eq!(catalog.spares(|path| path != Path::new(away)), [], "{away}");
    }
    let turn = Edit::Rotate(Rotation::quarter_turns(1));
    assert_eq!(catalog.apply(&[spares[0].0], &turn).len(), 1);
    assert_eq!(catalog.spares(|_| true), [], "one stands upright");
    assert_eq!(catalog.apply(&[spares[0].1], &turn).len(), 1);
    assert_eq!(catalog.spares(|_| true).len(), 1);
}

#[test]
fn one_copy_is_always_kept_even_if_the_best_was_rejected() {
    let photos = ["a.jpg", "b.jpg", "c.jpg"].map(|name| beach(name, 1));
    let mut catalog = Catalog::new(photos.to_vec(), Albums::default());
    let ranked = catalog.copies().groups[0].clone();
    let [best, second, third] = ranked[..] else { panic!("{ranked:?}") };
    assert_eq!(catalog.spares(|_| true), [(third, best), (second, best)]);
    let reject = Edit::Flag(Flag::Rejected);
    assert_eq!(catalog.apply(&[best], &reject).len(), 1);
    assert_eq!(catalog.spares(|_| true), [(third, second)], "the next best is kept");
    let away = catalog.entries()[second].path().to_path_buf();
    assert_eq!(catalog.spares(|path| path != away), [], "unless it is not there");
    assert_eq!(catalog.apply(&[second], &reject).len(), 1);
    assert_eq!(catalog.spares(|_| true), [], "the last one stays");
}

#[test]
fn what_the_photos_of_whole_groups_are_moves_along_and_the_rest_is_left_to_look_at() {
    let copies = Copies {
        groups: vec![vec![0, 1], vec![2, 3]],
        kin: HashMap::from([(1, (Kin::Same, 0)), (3, (Kin::Alike, 2))]),
    };
    let (whole, broken) = copies.moved(|at| at.checked_sub(1));
    assert_eq!((whole.groups, broken), (vec![vec![1, 2]], vec![vec![0]]));
    assert_eq!(whole.kin, HashMap::from([(2, (Kin::Alike, 1))]));
}
