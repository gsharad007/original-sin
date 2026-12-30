use eframe::egui::{self, Pos2, vec2};
use sin_catalog::develop::Develop;

use super::super::testing::{drawn, on_a_screen, run, texture};
use super::*;
use crate::app::library::testing::{entry, opened};
use crate::app::library::{Library, Zoom};
use crate::gallery::Gallery;

const PANE: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1000.0, y: 750.0 } };

/// Three photos of 4000 x 3000 and a video as big, in this order.
fn library() -> Library {
    let names = ["a.jpg", "b.jpg", "c.jpg", "d.mp4"].into_iter().zip(1..);
    let entries = names.map(|(name, day)| {
        let mut entry = entry(name, &format!("2024:03:0{day} 10:00:00"));
        entry.facts.shape = sin_core::Dimensions::try_new(4000, 3000);
        entry
    });
    opened(entries.collect())
}

/// What `show` asks the gallery for, by name, with thumbnails here of the
/// photos `known`, and how many shapes it draws.
fn asked(known: &[&str], show: impl Fn(&Scene<'_>, &dyn Fn(&str) -> usize)) -> (Vec<Key>, usize) {
    let library = library();
    let at = |name: &str| library.catalog.find(name.as_ref()).expect(name);
    on_a_screen(1.0, |ui| {
        let mut gallery = Gallery::default();
        for name in known {
            let entry = library.catalog.get(at(name)).expect("there");
            gallery.insert(Key::thumb(entry), texture(ui.ctx(), (256, 192)));
        }
        let before = drawn(ui);
        show(&Scene { library: &library, gallery: &gallery, ui }, &at);
        (gallery.take_wanted(), drawn(ui) - before)
    })
}

/// The names of the photos asked for whole, and how large, then those of
/// which pieces were.
fn names(keys: &[Key]) -> (Vec<(String, u32)>, Vec<String>) {
    let name = |look: &Look| look.path.display().to_string();
    let whole = keys.iter().filter_map(|key| match key {
        Key::Full(look, side) => Some((name(look), *side)),
        _ => None,
    });
    let pieces = keys.iter().filter_map(|key| match key {
        Key::Part(look, _) => Some(name(look)),
        _ => None,
    });
    (whole.collect(), pieces.collect())
}

#[test]
fn those_either_side_are_made_ready_but_for_videos_and_what_is_not_known() {
    let known = ["a.jpg", "c.jpg", "d.mp4"];
    let ahead = |name: &'static str| {
        let (keys, _) = asked(&known, |scene, at| scene.preload(&Viewer::new(at(name)), PANE));
        let mut whole = names(&keys).0;
        whole.sort();
        whole
    };
    let ready = |name: &str| (name.to_owned(), 1000);
    assert_eq!(ahead("b.jpg"), [ready("a.jpg"), ready("c.jpg")]);
    assert_eq!(ahead("c.jpg"), [], "one is a video, of the other there is no picture");
}

#[test]
fn a_photo_is_asked_for_as_large_as_it_shows_and_its_pieces_once_it_shows_larger() {
    let shown = |name: &'static str, zoom| {
        let (keys, laid) = asked(&["a.jpg", "d.mp4"], |scene, at| {
            let view = Viewer { zoom, ..Viewer::new(at(name)) };
            assert!(scene.photo((at(name), &view), PANE).rect.is_some());
        });
        assert!(laid > 0, "its thumbnail stands in");
        names(&keys)
    };
    let whole = |name: &str| vec![(name.to_owned(), 1000)];
    assert_eq!(shown("a.jpg", Zoom::Fit), (whole("a.jpg"), vec![]));
    let (full, pieces) = shown("a.jpg", Zoom::Scale(1.0));
    assert_eq!(full, whole("a.jpg"));
    assert!(!pieces.is_empty() && pieces.iter().all(|name| name == "a.jpg"));
    assert_eq!(shown("d.mp4", Zoom::Scale(1.0)), (whole("d.mp4"), vec![]), "a video has none");
}

#[test]
fn a_photo_at_rest_is_drawn_whole_however_slowly_the_last_was() {
    let library = library();
    let first = library.catalog.find("a.jpg".as_ref()).expect("the photo");
    let entry = library.catalog.get(first).expect("there");
    let asked = on_a_screen(1.0, |ui| {
        let mut gallery = Gallery::default();
        gallery.insert(Key::thumb(entry), texture(ui.ctx(), (256, 192)));
        gallery.tell_pace([Some(1), Some(1)]);
        let scene = Scene { library: &library, gallery: &gallery, ui };
        scene.photo((first, &Viewer::new(first)), PANE);
        gallery.take_wanted()
    });
    assert_eq!(names(&asked).0, [("a.jpg".to_owned(), 1000)]);
}

#[test]
fn a_video_that_plays_is_shown_as_it_does_and_not_asked_for() {
    let mut library = library();
    let video = library.catalog.find("d.mp4".as_ref()).expect("the video");
    let photo = library.catalog.find("a.jpg".as_ref()).expect("the photo");
    library.viewer = Some(Viewer { compare: vec![photo], ..Viewer::new(video) });
    let path = library.video_in_view().expect("in view");
    let asked = |at: usize, path: &std::path::Path| {
        on_a_screen(1.0, |ui| {
            let texture = Some(texture(ui.ctx(), (640, 480)));
            let (path, playing, muted) = (path.into(), true, false);
            let showing =
                Showing { path, texture, at: 0.5, duration: 2.0, playing, muted, problem: None };
            let mut gallery = Gallery::default();
            gallery.video = Some(showing);
            let scene = Scene { library: &library, gallery: &gallery, ui };
            let view = library.viewer.as_ref().expect("in view");
            let drawn = scene.photo((at, view), PANE);
            (drawn.rect.map(|rect| rect.size()), gallery.take_wanted().is_empty())
        })
    };
    assert_eq!(asked(video, &path), (Some(vec2(1000.0, 750.0)), true));
    assert_eq!(asked(video, "/other.mp4".as_ref()), (None, false), "another plays");
    assert_eq!(asked(photo, &path), (None, false), "the photo beside it does not play");
}

#[test]
fn the_saved_pieces_stay_while_a_slider_moves_until_the_photo_is_drawn_with_the_edits() {
    let zoom = Zoom::Scale(1.0);
    let (keys, _) = asked(&["a.jpg"], |scene, at| {
        scene.photo((at("a.jpg"), &Viewer { zoom, ..Viewer::new(at("a.jpg")) }), PANE);
    });
    let mut library = library();
    let at = library.catalog.find("a.jpg".as_ref()).expect("the photo");
    library.viewer = Some(Viewer { zoom, ..Viewer::new(at) });
    library.retouch.draft = Some(Develop { exposure: 9, ..Develop::default() });
    let entry = library.catalog.get(at).expect("there");
    let edited = Key::Full(Look::with(entry, library.shown_develop(at)), 1000);
    let laid = |here: &[Key]| {
        let (ctx, mut laid) = (egui::Context::default(), 0);
        let mut gallery = Gallery::default();
        gallery.tell_pace([None, Some(1)]);
        for key in here {
            gallery.insert(key.clone(), texture(&ctx, (8, 6)));
        }
        run(&ctx, 0.0, |ui| {
            let (scene, before) = (Scene { library: &library, gallery: &gallery, ui }, drawn(ui));
            scene.photo((at, library.viewer.as_ref().expect("in view")), PANE);
            laid = drawn(ui) - before;
        });
        laid
    };
    let pieces: Vec<Key> = keys.into_iter().filter(|key| matches!(key, Key::Part(..))).collect();
    let saved = [&[Key::thumb(entry)], &pieces[..]].concat();
    assert_eq!(laid(&saved) - laid(&saved[..1]), pieces.len());
    let newer = |here: &[Key]| laid(&[here, std::slice::from_ref(&edited)].concat());
    assert_eq!(newer(&saved), newer(&saved[..1]), "they would hide the edits");
}
