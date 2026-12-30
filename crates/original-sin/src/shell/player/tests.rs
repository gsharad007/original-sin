use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::shell::speaker::Shared;

/// A second-long clip with sound made by the real ffmpeg, when this
/// machine has one, in a folder of its own.
fn clip() -> Option<(tempfile::TempDir, PathBuf)> {
    let folder = tempfile::tempdir().expect("folder");
    let clip = folder.path().join("clip.mp4");
    let picture = ["-f", "lavfi", "-i", "testsrc=duration=1:size=160x120:rate=20"];
    let sound = ["-f", "lavfi", "-i", "sine=duration=1"];
    let kept = ["-pix_fmt", "yuv420p", "-g", "20", "-shortest"];
    let made = sin_fixtures::filmed(&[&picture[..], &sound, &kept].concat(), &clip);
    made.expect("filmed").then_some((folder, clip))
}

/// A player that opens its speaker with `open`, and a gallery to show in.
fn stage(open: fn() -> Option<Speaker>) -> (Player, Gallery) {
    (Player::new(open), Gallery::default())
}

/// The player's speaker, once it is open.
fn speaker(player: &mut Player) -> &Speaker {
    while !player.has_opened() {
        thread::sleep(Duration::from_millis(1));
    }
    player.speaker.as_ref().expect("the speaker")
}

/// Plays the clip on from `at`, and sees it stop at its end.
fn plays_to_the_end(player: &mut Player, gallery: &mut Gallery, (path, at): (PathBuf, f64)) {
    player.play(path, at);
    let ended = until(player, gallery, |s| !s.playing).expect("the end");
    assert!(ended.at > 0.8, "{}", ended.at);
}

/// Lets time run a little, then pauses: what showed before and after.
fn runs_then_pauses(player: &mut Player, gallery: &mut Gallery) -> (Showing, Showing) {
    let later = until(player, gallery, |s| s.at > 0.3).expect("time runs");
    player.pause();
    (later, until(player, gallery, |s| !s.playing).expect("paused"))
}

/// Ticks until `done` says so, or a minute passes: a machine at work on much
/// else may take many seconds to start ffmpeg.
fn until(
    player: &mut Player,
    gallery: &mut Gallery,
    done: impl Fn(&Showing) -> bool,
) -> Option<Showing> {
    let ctx = egui::Context::default();
    let started = crate::shell::clock::instant();
    while started.elapsed() < Duration::from_secs(60) {
        player.tick(&ctx, gallery);
        if let Some(showing) = gallery.video.clone() {
            if done(&showing) {
                return Some(showing);
            }
            assert_eq!(showing.problem, None, "it cannot be played");
        }
        thread::sleep(Duration::from_millis(5));
    }
    None
}

#[test]
fn a_video_plays_pauses_and_stops_at_its_end() {
    let Some((_folder, path)) = clip() else { return };
    let (mut player, mut gallery) = stage(|| None);
    player.play(path.clone(), 0.0);
    let started = until(&mut player, &mut gallery, |s| s.texture.is_some()).expect("a picture");
    assert!(started.playing && (started.duration - 1.0).abs() < 0.1, "{}", started.duration);
    let (later, paused) = runs_then_pauses(&mut player, &mut gallery);
    assert!(paused.at >= later.at);
    thread::sleep(Duration::from_millis(100));
    player.tick(&egui::Context::default(), &mut gallery);
    assert_eq!(gallery.video.as_ref().map(|s| s.at), Some(paused.at), "time stands still");
    plays_to_the_end(&mut player, &mut gallery, (path, paused.at));
}

#[test]
fn a_video_seeks_while_paused_and_goes_when_left() {
    let Some((_folder, path)) = clip() else { return };
    let (mut player, mut gallery) = stage(|| None);
    player.seek(path.clone(), 0.5);
    let seen = until(&mut player, &mut gallery, |s| s.texture.is_some()).expect("a picture");
    assert!(!seen.playing && (seen.at - 0.5).abs() < 0.01, "paused where sought");
    player.play(path.clone(), seen.at);
    until(&mut player, &mut gallery, |s| s.playing && s.at > 0.6).expect("plays on");
    player.mute(true);
    player.keep(Some(&path));
    assert!(player.playing.is_some());
    player.keep(None);
    player.tick(&egui::Context::default(), &mut gallery);
    assert!(gallery.video.is_none());
}

#[test]
fn playing_from_the_end_starts_again() {
    let Some((_folder, path)) = clip() else { return };
    let (mut player, mut gallery) = stage(|| None);
    player.play(path.clone(), 0.9);
    let ended = until(&mut player, &mut gallery, |s| s.texture.is_some() && !s.playing);
    let ended = ended.expect("the end");
    player.play(path, ended.at);
    let again = until(&mut player, &mut gallery, |s| s.texture.is_some() && s.at < 0.5);
    assert!(again.is_some_and(|s| s.playing));
}

#[test]
fn what_cannot_be_played_says_why() {
    let folder = tempfile::tempdir().expect("folder");
    let junk = folder.path().join("junk.mp4");
    std::fs::write(&junk, b"not a video").expect("write");
    let (mut player, mut gallery) = stage(|| None);
    player.seek(junk, 0.0);
    let told = until(&mut player, &mut gallery, |s| s.problem.is_some()).expect("a reason");
    assert!(told.texture.is_none() && !told.playing);
}

#[test]
fn the_clock_stands_still_until_it_runs() {
    let mut clock = Clock::at(2.0);
    assert!((clock.now() - 2.0).abs() < f64::EPSILON);
    clock.run(true);
    thread::sleep(Duration::from_millis(20));
    clock.run(true);
    clock.run(false);
    let stopped = clock.now();
    assert!(stopped > 2.01);
    thread::sleep(Duration::from_millis(20));
    assert!((clock.now() - stopped).abs() < f64::EPSILON);
}

/// A speaker with nothing behind it, eight thousand samples a second.
#[expect(clippy::unnecessary_wraps, reason = "opens like the real speaker")]
fn silent() -> Option<Speaker> {
    Some(Speaker::silent(8000, 1))
}

/// Plays the speaker's sound as a device would, 80 samples each hundredth
/// of a second, until told to stop.
fn listen(shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    drop(thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            shared.fill(&mut [0.0f32; 80]);
            thread::sleep(Duration::from_millis(10));
        }
    }));
}

#[test]
fn a_video_goes_on_without_its_speaker_and_the_next_finds_another() {
    let Some((_folder, path)) = clip() else { return };
    let (mut player, mut gallery) = stage(silent);
    player.play(path.clone(), 0.0);
    until(&mut player, &mut gallery, |s| s.texture.is_some()).expect("a picture");
    speaker(&mut player).unplug();
    let (_, paused) = runs_then_pauses(&mut player, &mut gallery);
    player.play(path, paused.at);
    assert!(!speaker(&mut player).shared.is_lost(), "another speaker");
    until(&mut player, &mut gallery, |s| s.texture.is_some()).expect("a picture");
    assert!(player.playing.as_ref().is_some_and(|p| p.sound.is_some()), "with sound again");
}

#[test]
fn the_sound_keeps_time_and_pauses_with_the_video() {
    let Some((_folder, path)) = clip() else { return };
    let (mut player, mut gallery) = stage(silent);
    player.mute(true);
    player.play(path.clone(), 0.0);
    let shared = Arc::clone(&speaker(&mut player).shared);
    let stop = Arc::new(AtomicBool::new(false));
    listen(Arc::clone(&shared), Arc::clone(&stop));
    let later = until(&mut player, &mut gallery, |s| s.at > 0.3).expect("time runs");
    assert!(player.playing.as_ref().is_some_and(|p| p.sound.is_some()), "kept by the sound");
    assert!(later.muted && shared.played() > 0);
    player.pause();
    let paused = until(&mut player, &mut gallery, |s| !s.playing).expect("paused");
    let heard = shared.played();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(shared.played(), heard, "the speaker pauses too");
    plays_to_the_end(&mut player, &mut gallery, (path, paused.at));
    stop.store(true, Ordering::SeqCst);
}

#[test]
fn a_slow_speaker_holds_up_the_video_but_not_the_window() {
    let Some((_folder, path)) = clip() else { return };
    let (mut player, mut gallery) = stage(|| None);
    let (wake, opening) = channel();
    player.opening = Some(opening);
    player.play(path, 0.0);
    player.mute(true);
    thread::sleep(Duration::from_millis(300));
    player.tick(&egui::Context::default(), &mut gallery);
    assert!(gallery.video.as_ref().is_some_and(|s| s.playing && s.texture.is_none()));
    wake.send(silent()).expect("still awaited");
    let seen = until(&mut player, &mut gallery, |s| s.texture.is_some()).expect("a picture");
    assert!(seen.muted && player.playing.as_ref().is_some_and(|p| p.sound.is_some()));
}

#[test]
fn a_speaker_is_looked_for_again_only_where_there_was_one() {
    let (mut player, _) = stage(|| None);
    assert!(player.open_speaker(), "the first video plays");
    player.took_speaker(None);
    assert!(!player.open_speaker(), "this computer has none");
    player.took_speaker(silent());
    assert!(!player.open_speaker(), "it is there");
    player.took_speaker(None);
    assert!(player.open_speaker(), "it may be back");
}
