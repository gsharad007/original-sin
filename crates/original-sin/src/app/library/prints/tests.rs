use std::path::Path;

use sin_core::{ContentHash, MediaKind, Said};

use super::*;
use crate::app::library::testing::library;

fn at(library: &Library, name: &str) -> usize {
    library.catalog.find(Path::new(name)).expect(name)
}

/// A print saved from a scan, saying what the scan said.
fn print(name: &str) -> Facts {
    let said = Said { caption: Some("Grandma".into()), ..Said::default() };
    let content = ContentHash::from_bytes([name.len().try_into().unwrap_or(0); 32]);
    Facts { said: Some(Box::new(said)), ..Facts::bare(name.into(), MediaKind::Photo, content) }
}

fn scanned(scan: &str, prints: Result<Vec<Facts>, String>) -> Scanned {
    Scanned { scan: scan.into(), prints }
}

/// What splitting the scans of the library at `root` gave.
fn split(root: &str, scans: Vec<Scanned>) -> Msg {
    Msg::Split(Box::new(Split { root: root.into(), scans }))
}

#[test]
fn the_chosen_scans_are_split_in_the_order_shown_and_never_videos() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg", "d.mp4"]);
    library.selected = [at(&library, "a.jpg"), at(&library, "c.jpg"), at(&library, "d.mp4")].into();
    let commands = library.split_prints(Msg::Start);
    let [Cmd::Split(splitting)] = &commands[..] else { panic!("{commands:?}") };
    let names: Vec<&Path> = splitting.items.iter().map(|i| i.origin.relative.as_path()).collect();
    assert_eq!(names, [Path::new("c.jpg"), Path::new("a.jpg")], "newest first, as shown");
    let task = library.tasks.get(Kind::Split).map(|task| (task.name, task.total));
    assert_eq!(task, Some(("Finding prints on scans", 2)));
}

#[test]
fn the_photo_in_the_viewer_is_split_and_nothing_is_split_without_a_photo() {
    let mut photo = library(&["a.jpg", "b.mp4"]);
    photo.viewer = Some(crate::app::library::Viewer::new(at(&photo, "a.jpg")));
    let commands = photo.split_prints(Msg::Start);
    assert!(matches!(&commands[..], [Cmd::Split(s)] if s.items.len() == 1), "{commands:?}");
    let mut video = library(&["b.mp4"]);
    video.viewer = Some(crate::app::library::Viewer::new(0));
    assert_eq!(video.split_prints(Msg::Start), Vec::<Cmd>::new());
    let told = "Choose the scans to split: photos of prints laid on a scanner.";
    assert_eq!(video.notice.as_deref(), Some(told));
}

/// What three scans gave: two prints, none, and an error.
fn three_scans() -> Vec<Scanned> {
    let saved = vec![print("scan (print 1).jpg"), print("scan (print 2).jpg")];
    vec![
        scanned("scan.jpg", Ok(saved)),
        scanned("blank.jpg", Ok(Vec::new())),
        scanned("gone.jpg", Err("gone.jpg could not be read.".into())),
    ]
}

#[test]
fn the_prints_join_the_library_chosen_and_what_was_found_is_told() {
    let mut library = library(&["scan.jpg", "blank.jpg", "gone.jpg"]);
    library.tasks.start(Kind::Split, 3);
    drop(library.split_prints(split("/lib", three_scans())));
    let first = at(&library, "scan (print 1).jpg");
    assert_eq!(library.selected, [first, at(&library, "scan (print 2).jpg")].into());
    let caption = library.catalog.get(first).and_then(|e| e.meta.caption.clone());
    assert_eq!(caption.as_deref(), Some("Grandma"), "each print says what the scan said");
    assert!(library.tasks.get(Kind::Split).is_none());
    assert_eq!(
        library.notice.as_deref(),
        Some(
            "Saved 2 prints from 1 scan beside them. No prints were found on blank.jpg. Prints \
                are found against the scanner's plain lid: leave a gap around each. gone.jpg \
                could not be read."
        )
    );
}

#[test]
fn stopping_before_any_scan_is_told() {
    let mut library = library(&["scan.jpg"]);
    drop(library.split_prints(split("/lib", Vec::new())));
    assert_eq!(library.notice.as_deref(), Some("Stopped before any scan was split."));
}

#[test]
fn prints_of_another_library_are_not_added_to_this_one() {
    let mut library = library(&["scan.jpg"]);
    library.tasks.start(Kind::Split, 3);
    drop(library.split_prints(split("/elsewhere", three_scans())));
    assert!(library.catalog.find(Path::new("scan (print 1).jpg")).is_none());
    assert!(library.tasks.get(Kind::Split).is_none());
    let told = "The prints were saved beside their scans in /elsewhere; open that library to \
                see them.";
    assert_eq!(library.notice.as_deref(), Some(told));
}
