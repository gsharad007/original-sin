//! Playing a video in the viewer, and keeping a part of it as a new video.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_library::video::trim::Cut;

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::{self as lib, viewer};
use crate::app::tasks::Kind;
use crate::gallery::Showing;

/// The library with its clip open in the viewer.
fn viewing_the_clip() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(Kind::Export);
    let clip = app.library.catalog.entries().iter().position(|e| e.name() == "c.mp4");
    drop(app.step(viewer::Msg::Open(clip.expect("the clip")).into()));
    harness(app)
}

/// The clip half a second into its two seconds, as the player shows it.
fn shown(harness: &mut Harness<'static, State>, playing: bool, problem: Option<&str>) {
    let path = harness.state().app.library.video_in_view().expect("the clip in view");
    let problem = problem.map(str::to_owned);
    let showing =
        Showing { path, texture: None, at: 0.5, duration: 2.0, playing, muted: false, problem };
    harness.state_mut().gallery.video = Some(showing);
    harness.run();
}

/// Whether the app asked the shell for a command `wanted` picks out.
fn sent(harness: &Harness<'static, State>, wanted: impl Fn(&lib::Cmd) -> bool) -> bool {
    harness.state().sent.iter().any(|command| matches!(command, Cmd::Library(c) if wanted(c)))
}

#[test]
fn the_play_button_plays_the_video_in_the_viewer() {
    let mut harness = viewing_the_clip();
    harness.run();
    harness.get_by_label("\u{25b6} Play").click();
    harness.run();
    let played = sent(
        &harness,
        |command| matches!(command, lib::Cmd::Play { path, from } if path.ends_with("trip/c.mp4") && from.abs() < 1e-9),
    );
    assert!(played, "sent {:?}", harness.state().sent);
}

#[test]
fn a_video_that_cannot_play_here_opens_in_the_system_player() {
    let mut harness = viewing_the_clip();
    shown(&mut harness, false, Some("This video cannot play here."));
    harness.get_by_label("This video cannot play here.");
    harness.get_by_label("Open in your video player").click();
    harness.run();
    let opened = sent(
        &harness,
        |command| matches!(command, lib::Cmd::OpenPath(path) if path.ends_with("trip/c.mp4")),
    );
    assert!(opened, "sent {:?}", harness.state().sent);
}

#[test]
fn the_playing_video_pauses_and_mutes() {
    let mut harness = viewing_the_clip();
    shown(&mut harness, true, None);
    harness.get_by_label("0:00 / 0:02");
    harness.get_by_label("\u{23f8}").click();
    harness.run();
    assert!(sent(&harness, |command| *command == lib::Cmd::Pause));
    harness.get_by_label("Mute").click();
    harness.run();
    assert!(harness.state().app.library.video.muted);
    assert!(sent(&harness, |command| *command == lib::Cmd::Mute(true)));
}

#[test]
fn a_marked_part_is_saved_as_a_new_video() {
    let mut harness = viewing_the_clip();
    shown(&mut harness, false, None);
    harness.get_by_label("Mark a part to keep it as a new video");
    harness.get_by_label("[ Start").click();
    harness.run();
    harness.get_by_label("0:00.5 \u{2013} 0:02.0");
    harness.get_by_label("Exact").click();
    harness.run();
    harness.get_by_label("Save the part").click();
    harness.run();
    let saved = sent(
        &harness,
        |command| matches!(command, lib::Cmd::Trim(job) if job.span == (0.5, 2.0) && job.cut == Cut::Exact),
    );
    assert!(saved, "sent {:?}", harness.state().sent);
}

#[test]
fn the_marks_can_be_cleared() {
    let mut harness = viewing_the_clip();
    shown(&mut harness, false, None);
    harness.get_by_label("End ]").click();
    harness.run();
    assert_eq!(harness.state().app.library.marks(), (None, Some(0.5)));
    harness.get_by_label("Clear").click();
    harness.run();
    assert_eq!(harness.state().app.library.marks(), (None, None));
}

#[test]
fn keys_play_mark_and_mute() {
    let mut harness = viewing_the_clip();
    shown(&mut harness, false, None);
    for key in [egui::Key::I, egui::Key::O, egui::Key::M, egui::Key::Space] {
        harness.key_press(key);
        harness.run();
    }
    let library = &harness.state().app.library;
    assert_eq!((library.marks(), library.video.muted), ((Some(0.5), Some(0.5)), true));
    let slideshow = library.viewer.as_ref().and_then(|viewer| viewer.slideshow);
    assert!(slideshow.is_none(), "Space plays the video, not a slideshow");
    let played = sent(
        &harness,
        |command| matches!(command, lib::Cmd::Play { from, .. } if (from - 0.5).abs() < 1e-9),
    );
    assert!(played, "sent {:?}", harness.state().sent);
}

#[test]
fn clicking_the_bar_moves_the_video() {
    let mut harness = viewing_the_clip();
    shown(&mut harness, false, None);
    harness.get_by_role(egui::accesskit::Role::Slider).click();
    harness.run();
    let sought = sent(
        &harness,
        |command| matches!(command, lib::Cmd::Seek { at, .. } if (0.5..1.5).contains(at)),
    );
    assert!(sought, "sent {:?}", harness.state().sent);
}
