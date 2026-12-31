use std::path::PathBuf;

use sin_core::{ContentHash, Facts, LiveId, LocalSecond, MediaKind};

use super::*;
use crate::Meta;

/// A file at `path`, weighing `bytes`, taken `at` seconds in when given.
fn file(path: &str, bytes: u64, at: Option<i64>) -> Entry {
    let extension = std::path::Path::new(path).extension().and_then(|e| e.to_str());
    let kind = extension.and_then(MediaKind::from_extension).unwrap_or(MediaKind::Photo);
    let facts = Facts {
        bytes,
        local: at.map(LocalSecond::from_unix),
        ..Facts::bare(PathBuf::from(path), kind, ContentHash::from_bytes([0; 32]))
    };
    Entry::new(facts, Meta::default())
}

#[test]
fn raw_and_jpeg_pairs_and_live_photos_are_stacked_under_the_picture() {
    let entries = [
        file("trip/IMG_0001.CR3", 30 << 20, Some(100)),
        file("trip/IMG_0001.JPG", 8 << 20, Some(100)),
        file("trip/IMG_0002.HEIC", 2 << 20, Some(200)),
        file("trip/img_0002.MOV", 3 << 20, Some(198)),
        file("trip/IMG_0003.JPG", 8 << 20, Some(300)),
    ];
    let stacks = Stacks::find(&entries);
    assert_eq!((stacks.len(), stacks.partners(1), stacks.partners(2)), (2, &[0][..], &[3][..]));
    assert_eq!(
        (stacks.cover_of(0), stacks.cover_of(3), stacks.cover_of(1)),
        (Some(1), Some(2), None)
    );
    assert_eq!((stacks.members(0), stacks.members(4)), (vec![1, 0], vec![4]));
    let mut shown = vec![0, 1, 2, 3, 4];
    stacks.hide(&mut shown);
    assert_eq!(shown, [1, 2, 4]);
    let mut videos_only = vec![3];
    stacks.hide(&mut videos_only);
    assert_eq!(videos_only, [3], "a partner shown without its cover stays");
}

#[test]
fn a_virtual_copy_stands_alone_beside_its_stack() {
    let jpeg = file("trip/IMG_0001.JPG", 8 << 20, Some(100));
    let copy = jpeg.copied(1, Meta::default());
    let entries = [file("trip/IMG_0001.CR3", 30 << 20, Some(100)), jpeg, copy];
    let stacks = Stacks::find(&entries);
    assert_eq!((stacks.len(), stacks.partners(1), stacks.cover_of(2)), (1, &[0][..], None));
    assert_eq!(stacks.members(2), [2]);
}

#[test]
fn names_shared_by_chance_make_no_stack() {
    let entries = [
        file("a/IMG_0001.JPG", 1, Some(0)),
        file("b/IMG_0001.CR3", 1, Some(0)),
        file("c/IMG_0001.JPG", 1, Some(0)),
        file("c/IMG_0001.HEIC", 1, Some(0)),
        file("c/IMG_0001.CR3", 1, Some(0)),
        file("d/IMG_0001.JPG", 1, Some(0)),
        file("d/IMG_0001.CR3", 1, Some(3 * 86_400)),
        file("e/IMG_0001.JPG", 1, Some(0)),
        file("e/IMG_0001.MOV", 900 << 20, Some(0)),
        file("f/IMG_0001.JPG", 1, None),
        file("f/IMG_0001.PNG", 1, None),
        file("g/IMG_0001.JPG", 1, None),
        file("g/IMG_0001.mp4", 1, Some(5)),
    ];
    let stacks = Stacks::find(&entries);
    let only_g = "only g: other folders, two pictures, days apart, a real video, a PNG";
    assert_eq!((stacks.len(), stacks.partners(11)), (1, &[12][..]), "{only_g}");
}

#[test]
fn with_no_stacks_nothing_is_hidden() {
    let mut shown = vec![0, 1, 2];
    Stacks::default().hide(&mut shown);
    assert_eq!(shown, [0, 1, 2]);
}

#[test]
fn what_each_file_can_be() {
    assert_eq!(part(&file("a.hif", 1, None)), Some(Part::Cover));
    assert_eq!(part(&file("a.dng", 1, None)), Some(Part::Raw));
    assert_eq!(part(&file("a.mp4", 1, None)), Some(Part::Live));
    assert_eq!(part(&file("a.mp4", LiveId::MOST_VIDEO_BYTES + 1, None)), None);
    assert_eq!(part(&file("a.gif", 1, None)), None);
    assert_eq!(part(&file("noextension", 1, None)), None);
}

/// A file of a Live Photo carrying the identifier `id`.
fn live(path: &str, id: u8) -> Entry {
    let mut entry = file(path, 2 << 20, Some(100));
    entry.facts.live = Some(LiveId::from_bytes([id; 16]));
    entry
}

#[test]
fn a_live_photos_halves_are_paired_by_their_identifier_whatever_their_names() {
    let entries = [
        live("trip/IMG_0007.HEIC", 1),
        live("trip/IMG_0007 (1).MOV", 1),
        file("trip/IMG_0007.DNG", 30 << 20, Some(100)),
        live("elsewhere/IMG_0007.MOV", 1),
    ];
    let stacks = Stacks::find(&entries);
    assert_eq!((stacks.len(), stacks.partners(0)), (1, &[1, 2][..]), "by identifier, then name");
    assert_eq!(stacks.cover_of(3), None, "the identifier pairs only within a folder");
}

#[test]
fn a_video_named_like_a_photo_but_another_photos_is_not_paired_with_it() {
    let entries = [
        live("a/IMG_0001.HEIC", 1),
        live("a/IMG_0001.MOV", 2),
        live("b/IMG_0002.HEIC", 3),
        file("b/IMG_0002.MOV", 2 << 20, Some(100)),
        file("c/IMG_0003.JPG", 1, Some(100)),
        live("c/IMG_0003.MOV", 4),
    ];
    let stacks = Stacks::find(&entries);
    assert_eq!(stacks.cover_of(1), None, "the identifiers differ");
    assert_eq!((stacks.cover_of(3), stacks.cover_of(5)), (Some(2), Some(4)), "one half says none");
}

#[test]
fn two_pictures_with_one_identifier_are_paired_by_name_or_not_at_all() {
    let entries = [
        live("a/IMG_0001.HEIC", 1),
        live("a/IMG_0001.JPG", 1),
        live("a/IMG_0001.MOV", 1),
        live("a/IMG_E0002.JPG", 2),
        live("a/IMG_0002.HEIC", 2),
        live("a/IMG_0002.MOV", 2),
    ];
    let stacks = Stacks::find(&entries);
    assert_eq!(stacks.cover_of(2), None, "a HEIC and a JPEG of one name");
    assert_eq!(stacks.cover_of(5), Some(4), "the edited copy is named otherwise");
}

#[test]
fn a_partner_by_name_and_by_identifier_is_kept_once() {
    let stacks = Stacks::find(&[live("IMG_0001.HEIC", 1), live("IMG_0001.MOV", 1)]);
    assert_eq!(stacks.partners(0), [1]);
}

#[test]
fn a_stack_is_parted_only_when_its_cover_goes_without_a_partner() {
    let entries = [file("a.jpg", 1, None), file("a.dng", 1, None), file("b.jpg", 1, None)];
    let stacks = Stacks::find(&entries);
    assert!(stacks.are_parted(|at| at == 0));
    assert!(!stacks.are_parted(|at| at == 1), "the cover stays");
    assert!(!stacks.are_parted(|at| at == 2) && !stacks.are_parted(|_| true));
}
