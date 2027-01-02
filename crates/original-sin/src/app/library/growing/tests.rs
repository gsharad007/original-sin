use std::path::Path;

use sin_catalog::{Area, Edit, Face};

use super::*;
use crate::app::library::testing::library;

/// Where the faces are marked, all alike.
const FACE: Area = Area { x: 5000, y: 4000, w: 3000, h: 3000 };

/// Photos a day apart, with Ana's face marked on those named.
fn with_ana(names: &[&str], marked: &[&str]) -> Library {
    let mut library = library(names);
    for name in marked {
        let at = library.catalog.find(Path::new(name)).expect(name);
        let face = Face { name: "Ana".into(), area: Some(FACE) };
        drop(library.catalog.apply(&[at], &Edit::AddPerson(face)));
    }
    library
}

/// The library with Ana's dialog open and every setting changed.
fn set_up(library: &mut Library) -> GrowOptions {
    assert_eq!(library.grow(Msg::Open("Ana".into())), Vec::<Cmd>::new());
    assert_eq!(library.growing.person.as_deref(), Some("Ana"));
    let options =
        GrowOptions { size: Size::ALL[0], pace: Pace::ALL[2], blend: false, dates: false };
    let changes =
        [Msg::Size(options.size), Msg::Pace(options.pace), Msg::Blend(false), Msg::Dates(false)];
    for msg in changes {
        assert_eq!(library.grow(msg), Vec::<Cmd>::new());
    }
    options
}

#[test]
fn the_dialog_keeps_its_settings_and_makes_the_video_of_her_photos_oldest_first() {
    let mut library = with_ana(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"], &["c.jpg", "a.jpg"]);
    library.slideshowing.options.music = Some("/music/tune.mp3".into());
    let ana = sin_catalog::Relatives { born: "2020-03-01".into(), ..Default::default() };
    library.catalog.albums.relate("Ana", &ana);
    let options = set_up(&mut library);
    let commands = library.grow(Msg::Make);
    let [Cmd::Grow(making)] = &commands[..] else { panic!("{commands:?}") };
    let paths: Vec<_> = making.photos.iter().map(|grown| grown.item.relative.clone()).collect();
    assert_eq!(paths, [PathBuf::from("a.jpg"), PathBuf::from("c.jpg")]);
    let whens: Vec<_> = making.photos.iter().map(|grown| grown.when.as_str()).collect();
    assert_eq!(whens, ["March 2024 \u{b7} 4", "March 2024 \u{b7} 4"]);
    assert_eq!(making.photos[0].face, FACE);
    assert_eq!((making.person.as_str(), making.options), ("Ana", options));
    assert_eq!(making.music.as_deref(), Some(Path::new("/music/tune.mp3")));
    assert_eq!(library.growing.person, None, "the dialog closes");
    assert_eq!(library.growing.options, options, "and keeps its settings for next time");
    let task = library.tasks.get(Kind::Grow).map(|task| (task.name, task.total));
    let steps = grow::steps(2, options.pace) + 1;
    assert_eq!(task, Some(("Making a growing-up video", steps)), "the frames, then the music");
}

#[test]
fn the_length_counts_the_first_and_last_held() {
    let mut library = with_ana(&["a.jpg", "b.jpg", "c.jpg"], &["a.jpg", "b.jpg", "c.jpg"]);
    drop(library.grow(Msg::Open("Ana".into())));
    assert_eq!(library.growing.photos.len(), 3);
    let seconds = library.growing_seconds();
    assert!((seconds - 3.6).abs() < 1e-9, "a second, then 0.4, then two: {seconds}");
    drop(library.grow(Msg::Close));
    assert_eq!(library.growing.person, None);
    assert_eq!(library.grow(Msg::Make), Vec::<Cmd>::new(), "nothing to make once closed");
}

#[test]
fn one_day_of_photos_is_not_enough_and_says_how_to_mark_more() {
    let mut library = with_ana(&["a.jpg", "b.jpg"], &["a.jpg"]);
    drop(library.grow(Msg::Open("Ana".into())));
    assert_eq!(library.growing.person, None);
    let told = library.notice.as_deref().expect("told why");
    assert!(told.starts_with("Watching Ana grow needs their face marked"), "{told}");
    let mut closed = Library::default();
    drop(closed.grow(Msg::Open("Ana".into())));
    assert_eq!((closed.growing.person.as_deref(), closed.notice.as_deref()), (None, None));
}

#[test]
fn a_made_video_is_told_and_the_library_read_again() {
    let mut library = with_ana(&["a.jpg", "b.jpg"], &["a.jpg", "b.jpg"]);
    library.tasks.start(Kind::Grow, 2);
    let root = library.root.clone().expect("a library");
    let path = root.join("Slideshows").join("Ana growing up.mp4");
    let commands = library.grow(Msg::Made(Ok(path)));
    assert!(matches!(&commands[..], [Cmd::Open { root: read, .. }] if *read == root));
    let told = Path::new("Slideshows").join("Ana growing up.mp4").display().to_string();
    assert_eq!(library.notice, Some(format!("Saved the video as {told}.")));
    assert!(library.tasks.get(Kind::Grow).is_none());
    let failed = library.grow(Msg::Made(Err("Making a video needs ffmpeg.".into())));
    assert_eq!(failed, Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("Making a video needs ffmpeg."));
}

#[test]
fn reading_the_library_again_closes_the_dialog() {
    let mut library = with_ana(&["a.jpg", "b.jpg"], &["a.jpg", "b.jpg"]);
    drop(library.grow(Msg::Open("Ana".into())));
    let catalog = library.catalog.clone();
    library.adopt(catalog, None);
    assert_eq!((library.growing.person.as_deref(), library.growing.photos.len()), (None, 0));
    assert_eq!(library.grow(Msg::Make), Vec::<Cmd>::new(), "nothing made of photos that moved");
}
