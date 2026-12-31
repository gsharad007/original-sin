//! Whatever the app makes can be made again from its originals and what it
//! says of itself alone: the same to the byte, as a new file.

use std::collections::BTreeMap;

use sin_catalog::{Making, Original};

use super::untouched::{done, made_below};
use super::*;
use crate::app::library::remake;
use crate::app::library::testing::opened;

mod firsts;
use firsts::{
    clip_and_tune, exports, growing_up, joined_and_split, originals, pages, slideshow_and_trim,
};

/// The library as it is on the disk now.
fn library(root: &Path) -> crate::app::library::Library {
    let found =
        sin_library::open(root, sin_library::Cached::default(), &Cancel::default(), &|_| {})
            .expect("opened");
    let mut library = opened(found.catalog.entries().to_vec());
    library.root = Some(root.into());
    library
}

/// Every file made so far, and what it holds: those that say how they were
/// made.
fn made(folders: [&Path; 2]) -> BTreeMap<PathBuf, Vec<u8>> {
    let files = folders.into_iter().flat_map(made_below);
    let files = files.filter(|path| sin_library::told(path).expect("read").is_some());
    files.map(|path| (path.clone(), std::fs::read(path).expect("read"))).collect()
}

/// Makes the file again as the dialog does, once it says it can.
fn make_again(root: &Path, file: &Path) {
    let mut library = library(root);
    drop(library.on(remake::Msg::Open.into()));
    assert_eq!(library.on(remake::Msg::Choose.into()).len(), 1);
    let (post, inbox) = post();
    let asking = remake::Asking {
        file: Some(file.into()),
        music: Some(root.join("tune.wav")).filter(|tune| tune.is_file()),
    };
    run_here(Cmd::ReadMaking(asking), post);
    let read = hear(&inbox, |msg| match msg {
        Library::Remake(msg) => Some(msg),
        _ => None,
    });
    drop(library.on(read.into()));
    let ready = library.remaking.as_ref().map(|remaking| remaking.ready.clone());
    assert!(matches!(ready, Some(Ok(_))), "{file:?}: {ready:?}");
    let commands = library.on(remake::Msg::Make.into());
    assert_eq!((commands.len(), library.remaking.is_none()), (1, true));
    commands.into_iter().for_each(done);
}

/// Makes everything, moves the originals to a folder of their own, and
/// makes everything again.
fn makes_the_same(first: impl Fn(&Path, &Path) -> Vec<Cmd>, count: usize) {
    let (root, out) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let (root, out) = (root.path(), out.path());
    let originals = originals(root);
    first(root, out).into_iter().for_each(done);
    let before = made([root, out]);
    assert_eq!(before.len(), count, "{:?}", before.keys());
    let moved = root.join("moved");
    std::fs::create_dir(&moved).expect("folder");
    let held: Vec<Vec<u8>> = originals
        .iter()
        .map(|name| {
            std::fs::rename(root.join(name), moved.join(name)).expect("moved");
            std::fs::read(moved.join(name)).expect("read")
        })
        .collect();
    for (file, bytes) in &before {
        let earlier = made([root, out]);
        make_again(root, file);
        let mut later = made([root, out]);
        for (path, bytes) in &earlier {
            assert!(later.remove(path).as_ref() == Some(bytes), "{path:?} is as it was");
        }
        let new: Vec<_> = later.into_iter().collect();
        assert!(matches!(&new[..], [(_, again)] if again == bytes), "{file:?} differs");
    }
    for (name, bytes) in originals.iter().zip(held) {
        assert!(std::fs::read(moved.join(name)).expect("read") == bytes, "{name} is untouched");
    }
}

#[test]
fn copies_in_every_format_are_made_again_to_the_byte() {
    makes_the_same(exports, 5);
}

/// Makes these videos and makes them again, when this machine can.
fn makes_the_same_videos(first: fn(&Path) -> Vec<Cmd>, count: usize) {
    let can = sin_imaging::video::ffmpeg().is_some();
    let videos = |root: &Path, _: &Path| if clip_and_tune(root) { first(root) } else { vec![] };
    makes_the_same(videos, if can { count } else { 0 });
}

#[test]
fn slideshows_and_trimmed_videos_are_made_again_to_the_byte() {
    makes_the_same_videos(slideshow_and_trim, 2);
}

#[test]
fn growing_up_videos_are_made_again_to_the_byte() {
    makes_the_same_videos(growing_up, 1);
}

#[test]
fn pages_and_collages_are_made_again_to_the_byte() {
    makes_the_same(pages, 3);
}

#[test]
fn photos_joined_into_one_and_split_are_made_again_to_the_byte() {
    makes_the_same(joined_and_split, 4);
}

#[test]
fn the_music_asked_about_goes_with_the_file_only_if_it_was_made_with_it() {
    let folder = tempfile::tempdir().expect("temp");
    let at = |name: &str| folder.path().join(name);
    let tune = Original::whole(&at("tune.mp3"), sin_engine::hash_of(b"a tune"));
    let making = Making::new("slideshow", vec![tune.with("Use", &"music")]);
    let beside = sin_catalog::xmp::telling(None, &making);
    let files = [("show.mp4", ""), ("show.mp4.xmp", &*beside), ("bare.mp4", "")];
    for (name, said) in files.into_iter().chain([("tune.mp3", "a tune"), ("other.mp3", "other")]) {
        std::fs::write(at(name), said).expect("write");
    }
    let music_with = |file: &str, music: &str| {
        let (post, inbox) = post();
        let asking = remake::Asking { file: Some(at(file)), music: Some(at(music)) };
        remaking::read(asking, &post);
        hear(&inbox, |msg| match msg {
            Library::Remake(remake::Msg::Read(found)) => Some(found.music),
            _ => None,
        })
    };
    assert_eq!(music_with("show.mp4", "tune.mp3"), Some(at("tune.mp3")));
    assert_eq!(music_with("show.mp4", "other.mp3"), None);
    assert_eq!(music_with("bare.mp4", "gone.mp3"), None, "none was asked for, and none is there");
}

#[test]
fn music_is_told_by_its_bytes_if_it_can_be_read() {
    let folder = tempfile::tempdir().expect("temp");
    let tune = folder.path().join("tune.mp3");
    std::fs::write(&tune, b"a tune").expect("write");
    let (post, inbox) = post();
    remaking::hear(folder.path().join("gone.mp3"), &post);
    remaking::hear(tune.clone(), &post);
    let (heard, content) = hear(&inbox, |msg| match msg {
        Library::Remake(remake::Msg::Heard(music, content)) => Some((music, content)),
        _ => None,
    });
    assert_eq!((heard, content), (tune, sin_engine::hash_of(b"a tune")));
}
