use sin_catalog::Edit;
use sin_output::watermark::{Corner, Watermark};

use super::*;
use crate::app::library::tools::{self, Purpose, Tool};
use crate::app::library::{Field, testing::library};

fn gallery(shown: usize, problems: &[&str], stopped: bool) -> Gallery {
    Gallery {
        page: "/out/Trip/index.html".into(),
        shown,
        problems: problems.iter().map(|&p| p.to_owned()).collect(),
        stopped,
    }
}

#[test]
fn a_gallery_asks_where_then_makes_the_photos_shown_with_captions_and_days() {
    let mut library = library(&["a.jpg", "clip.mp4", "b.jpg"]);
    drop(library.catalog.apply(&[0], &Edit::Caption(Some("Lunch".into()))));
    let asked = library.tool(tools::Msg::Run(Tool::Gallery));
    assert_eq!(asked, [Cmd::PickFolder(Purpose::Gallery)]);
    let started = library.tool(tools::Msg::Picked(Purpose::Gallery, "/out".into()));
    let [Cmd::Gallery(making)] = started.as_slice() else { panic!("{started:?}") };
    let shown: Vec<_> =
        making.items.iter().map(|i| (i.caption.as_str(), i.when.as_str())).collect();
    assert_eq!(shown, [("", "3 March 2024"), ("Lunch", "1 March 2024")], "in the order shown");
    let options = &making.options;
    assert_eq!((options.parent.to_str(), options.title.as_str()), (Some("/out"), "Photos"));
    assert_eq!((options.side, options.watermark.as_ref()), (2048, None));
    assert!(library.tasks.is_running(Kind::Gallery));
    assert_eq!(library.tool(tools::Msg::Run(Tool::Gallery)), []);
}

#[test]
fn the_export_settings_size_and_stamp_it_and_a_typed_title_names_it() {
    let mut library = library(&["a.jpg"]);
    *library.draft_mut(Field::Side) = "1200".into();
    *library.draft_mut(Field::Watermark) = "\u{a9} Me".into();
    *library.draft_mut(Field::ShareTitle) = " Summer ".into();
    let started = library.make_gallery("/lib".into(), "/out".into(), &[0]);
    let [Cmd::Gallery(making)] = started.as_slice() else { panic!("{started:?}") };
    let stamp = Watermark { text: "\u{a9} Me".into(), corner: Corner::default() };
    assert_eq!((making.options.side, making.options.watermark.as_ref()), (1200, Some(&stamp)));
    assert_eq!(making.options.title, "Summer");
}

#[test]
fn videos_alone_make_no_gallery() {
    let mut library = library(&["clip.mp4"]);
    assert_eq!(library.make_gallery("/lib".into(), "/out".into(), &[0]), []);
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("no photos")));
    assert!(!library.tasks.is_running(Kind::Gallery));
}

#[test]
fn galleries_are_named_after_what_is_shown() {
    let named = |collection| title_of(&collection);
    assert_eq!(named(Collection::Album("Rome".into())), "Rome");
    assert_eq!(named(Collection::Town("IT".into(), "Rome".into())), "Rome");
    assert_eq!(named(Collection::Year(2024)), "2024");
    assert_eq!(named(Collection::Favorites), "Favourites");
    assert_eq!(named(Collection::Folder("2024/Trip".into())), "Trip");
    assert_eq!(named(Collection::Folder(PathBuf::new())), "Photos");
    assert_eq!(named(Collection::Blurry), "Photos");
}

#[test]
fn a_made_gallery_is_opened_and_what_was_left_out_told() {
    let mut library = library(&["a.jpg"]);
    drop(library.make_gallery("/lib".into(), "/out".into(), &[0]));
    let opened = library.share(Msg::Made(Ok(gallery(2, &[], false))));
    assert_eq!(opened, [Cmd::OpenPath("/out/Trip/index.html".into())]);
    assert!(!library.tasks.is_running(Kind::Gallery));
    assert_eq!(library.notice.as_deref(), Some("Made a web gallery of 2 photos in /out/Trip."));
    drop(library.share(Msg::Made(Ok(gallery(1, &["x.jpg: not a picture"], false)))));
    let one = "Made a web gallery of 1 photo in /out/Trip. One was left out: x.jpg: not a picture";
    assert_eq!(library.notice.as_deref(), Some(one));
    drop(library.share(Msg::Made(Ok(gallery(1, &["x", "y"], false)))));
    assert!(
        library.notice.as_deref().is_some_and(|n| n.ends_with("2 were left out, the first: x"))
    );
}

#[test]
fn a_stopped_or_failed_gallery_is_not_opened() {
    let mut library = library(&["a.jpg"]);
    assert_eq!(library.share(Msg::Made(Ok(gallery(3, &[], true)))), []);
    let stopped = "Stopped. The gallery in /out/Trip shows the 3 photos made.";
    assert_eq!(library.notice.as_deref(), Some(stopped));
    assert_eq!(library.share(Msg::Made(Ok(gallery(0, &["x"], false)))), []);
    assert_eq!(library.share(Msg::Made(Err("disk full".into()))), []);
    assert_eq!(library.notice.as_deref(), Some("Could not make the gallery: disk full"));
}

#[test]
fn photos_that_hold_the_same_go_in_a_gallery_under_marks_of_their_own() {
    let mut library = library(&["a.jpg", "b.jpg", "c.mp4", "d.jpg"]);
    let mut entries = library.catalog.entries().to_vec();
    entries[3].facts.content = entries[0].facts.content;
    library.catalog = sin_catalog::Catalog::new(entries, sin_catalog::Albums::default());
    let started = library.make_gallery("/lib".into(), "/out".into(), &[3, 2, 1, 0]);
    let [Cmd::Gallery(making)] = started.as_slice() else { panic!("{started:?}") };
    let marks: Vec<Mark> = making.items.iter().map(|item| item.mark).collect();
    assert_eq!(marks, library.catalog.marks(&[3, 1, 0]));
    assert!(marks[0] != marks[2] && making.items[2].relative.ends_with("a.jpg"));
}
