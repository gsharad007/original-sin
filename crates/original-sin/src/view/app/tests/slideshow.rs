//! Slideshow videos: the dialog from the Tools menu, and what it sends.

use std::path::PathBuf;

use eframe::egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_library::video::slideshow::{Size, SlideshowOptions};

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::Cmd as LibraryCmd;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn opened(music: Option<PathBuf>) -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    app.library.slideshowing.options.music = music;
    let mut harness = harness(app);
    press(&mut harness, "Tools");
    press(&mut harness, "Make a slideshow video\u{2026}");
    harness
}

fn sent(harness: &Harness<'static, State>) -> Option<(usize, SlideshowOptions)> {
    harness.state().sent.iter().find_map(|command| match command {
        Cmd::Library(LibraryCmd::Slideshow(showing)) => {
            Some((showing.items.len(), showing.options.clone()))
        }
        _ => None,
    })
}

#[test]
fn the_dialog_sets_size_pace_fades_and_zoom_then_makes_the_video() {
    let mut harness = opened(None);
    harness.get_by_label("Slideshow video of 2 photos");
    harness.get_by_label("About 0:08 long. Saved as a video in the library's Slideshows folder; the photos stay as they are.");
    for label in ["720p", "6 s", "Fade from one photo to the next", "Zoom in and out slowly"] {
        press(&mut harness, label);
    }
    harness.get_by_label("None");
    press(&mut harness, "Make video");
    let options =
        SlideshowOptions { size: Size::ALL[1], seconds: 6, fade: false, zoom: false, music: None };
    assert_eq!(sent(&harness), Some((2, options)));
    assert!(!harness.state().app.library.slideshowing.open);
}

#[test]
fn music_is_chosen_by_the_system_and_can_be_let_go() {
    let mut harness = opened(Some(PathBuf::from("/music/tune.mp3")));
    harness.get_by_label("tune.mp3");
    press(&mut harness, "Choose\u{2026}");
    let asked = |c: &Cmd| matches!(c, Cmd::Library(LibraryCmd::PickMusic));
    assert!(harness.state().sent.iter().any(asked));
    press(&mut harness, "No music");
    assert_eq!(harness.state().app.library.slideshowing.options.music, None);
    press(&mut harness, "Cancel");
    assert!(!harness.state().app.library.slideshowing.open);
    assert_eq!(sent(&harness), None);
}

#[test]
fn enter_makes_the_video() {
    let mut harness = opened(None);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(sent(&harness).map(|(count, _)| count), Some(2));
}
