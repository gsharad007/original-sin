use std::path::PathBuf;

use super::*;
use crate::app::library::testing::library;
use crate::app::library::tools::{Msg, Tool};
use crate::app::library::{Field, Viewer};

/// The names of the files an export takes, in order.
fn exported(library: &mut Library) -> Vec<PathBuf> {
    let commands = library.tool(Msg::Picked(Purpose::Export, "/out".into()));
    let [Cmd::Export { items, .. }] = &commands[..] else { panic!("{commands:?}") };
    let names = items.iter().map(|item| item.relative.clone()).collect();
    library.tasks.finish(Kind::Export);
    names
}

#[test]
fn one_photo_chosen_or_open_is_all_that_is_shared() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    let paths = |library: &Library, at: &[usize]| -> Vec<PathBuf> {
        let entries = at.iter().filter_map(|&at| library.catalog.get(at));
        entries.map(|entry| entry.path().to_path_buf()).collect()
    };
    let shown = library.shown.clone();
    let all = paths(&library, &shown);
    assert_eq!(exported(&mut library), all, "with none chosen, every one shown");
    library.selected = [shown[1]].into();
    assert_eq!(exported(&mut library), paths(&library, &shown[1..2]), "the one chosen");
    library.viewer = Some(Viewer::new(shown[2]));
    assert_eq!(exported(&mut library), paths(&library, &shown[2..]), "the one looked at");
}

#[test]
fn what_copies_are_made_of_and_how_is_said_before_any_is_made() {
    let mut library = library(&["a.jpg", "b.jpg", "clip.mp4"]);
    assert_eq!(
        library.copies_told(),
        "Copies of all shown: 2 photos as JPEG, at most 2048 pixels wide or high, no watermark. \
            Videos left out: 1. To include them, choose \u{201c}Original file\u{201d} under \
            Share, Export settings."
    );
    library.selected = [library.catalog.find("a.jpg".as_ref()).expect("a")].into();
    library.format = Format::Png;
    library.draft_mut(Field::Side).clear();
    *library.draft_mut(Field::Watermark) = "Ann".into();
    let told = "Copies: 1 photo as PNG, in full size, marked \u{201c}Ann\u{201d}.";
    assert_eq!(library.copies_told(), told);
    let names = [(Format::Avif { quality: 80 }, "AVIF"), (Format::WebP, "WebP")];
    for (format, name) in names.into_iter().chain([(Format::Tiff, "TIFF")]) {
        library.format = format;
        assert!(library.copies_told().contains(name));
    }
    library.format = Format::Original;
    library.selected.clear();
    assert_eq!(library.copies_told(), "Copies of all shown: 3 files as they are, without edits.");
    library.selected = library.shown.iter().copied().take(1).collect();
    assert_eq!(library.copies_told(), "Copies: 1 file as it is, without edits.");
}

#[test]
fn videos_left_out_of_an_export_are_told_of_when_it_is_done() {
    let mut library = library(&["a.jpg", "clip.mp4", "film.mp4"]);
    assert_eq!(library.tool(Msg::Run(Tool::Export)), [Cmd::PickFolder(Purpose::Export)]);
    drop(library.tool(Msg::Picked(Purpose::Export, "/out".into())));
    drop(library.tool(Msg::Finished(Kind::Export, "Exported 1 of 1.".into())));
    let notice = library.notice.clone().expect("told");
    assert!(notice.starts_with("Exported 1 of 1. Videos left out: 2."), "{notice}");
    library.format = Format::Original;
    assert_eq!(exported(&mut library).len(), 3);
    drop(library.tool(Msg::Picked(Purpose::Export, "/out".into())));
    drop(library.tool(Msg::Finished(Kind::Export, "Exported 3 of 3.".into())));
    assert_eq!(library.notice.as_deref(), Some("Exported 3 of 3."));
}

#[test]
fn videos_alone_are_refused_before_a_folder_is_asked_for() {
    let mut library = library(&["clip.mp4"]);
    assert_eq!(library.tool(Msg::Run(Tool::Export)), []);
    let notice = library.notice.clone().expect("told");
    assert!(notice.starts_with("There are no photos here to export. Videos left out: 1."));
    library.format = Format::Original;
    assert_eq!(library.tool(Msg::Run(Tool::Export)), [Cmd::PickFolder(Purpose::Export)]);
    library.shown.clear();
    assert_eq!(library.tool(Msg::Run(Tool::Upload)), []);
    assert_eq!(library.notice.as_deref(), Some("There are no photos here to upload."));
}

#[test]
fn the_videos_left_out_are_not_counted_as_copies_to_make() {
    let mut library = library(&["a.jpg", "b.jpg", "clip.mp4"]);
    drop(library.tool(Msg::Picked(Purpose::Export, "/out".into())));
    assert_eq!(library.tasks.get(Kind::Export).map(|task| task.total), Some(2));
}
