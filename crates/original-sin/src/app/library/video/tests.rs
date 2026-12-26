use super::*;
use crate::app::library::testing::library;
use crate::app::library::viewer;

/// A library of a photo and two videos, with `name` in the viewer.
fn viewing(name: &str) -> Library {
    let mut library = library(&["a.jpg", "clip.mp4", "other.mov"]);
    open(&mut library, name);
    library
}

fn open(library: &mut Library, name: &str) {
    let at = library.catalog.entries().iter().position(|e| e.name() == name).expect("there");
    library.view(viewer::Msg::Open(at));
}

#[test]
fn playing_goes_to_the_player_only_for_a_video_in_view() {
    let mut library = viewing("clip.mp4");
    let path = PathBuf::from("/lib/clip.mp4");
    assert_eq!(library.video(Msg::Play(1.5)), [Cmd::Play { path: path.clone(), from: 1.5 }]);
    assert_eq!(library.video(Msg::Seek(3.0)), [Cmd::Seek { path, at: 3.0 }]);
    assert_eq!(library.video(Msg::Pause), [Cmd::Pause]);
    assert_eq!(library.video(Msg::Mute(true)), [Cmd::Mute(true)]);
    assert!(library.video.muted);
    let mut photo = viewing("a.jpg");
    assert_eq!(photo.video(Msg::Play(0.0)), Vec::<Cmd>::new());
    assert_eq!(photo.video_in_view(), None);
}

#[test]
fn marks_belong_to_one_video() {
    let mut library = viewing("clip.mp4");
    drop(library.video(Msg::Mark(End::Start, 1.0)));
    drop(library.video(Msg::Mark(End::End, -2.0)));
    assert_eq!(library.marks(), (Some(1.0), Some(0.0)));
    open(&mut library, "other.mov");
    assert_eq!(library.marks(), (None, None), "not on this one");
    drop(library.video(Msg::Mark(End::End, 4.0)));
    assert_eq!(library.marks(), (None, Some(4.0)), "the first video's marks let go");
    drop(library.video(Msg::Unmark));
    assert_eq!(library.marks(), (None, None));
    open(&mut library, "a.jpg");
    drop(library.video(Msg::Mark(End::Start, 1.0)));
    assert_eq!(library.video.marked, Some("other.mov".into()), "a photo takes no marks");
}

#[test]
fn trimming_saves_the_marked_part_in_the_background() {
    let mut library = viewing("clip.mp4");
    drop(library.video(Msg::Cut(Cut::Exact)));
    drop(library.video(Msg::Mark(End::Start, 2.0)));
    let commands = library.video(Msg::Trim(10.0));
    let clip = library.catalog.entries().iter().find(|entry| entry.path() == "clip.mp4");
    let content = clip.expect("the clip").facts.content;
    let wanted = Trimming {
        root: "/lib".into(),
        path: "clip.mp4".into(),
        content,
        span: (2.0, 10.0),
        cut: Cut::Exact,
    };
    assert_eq!(commands, [Cmd::Trim(wanted)]);
    assert_eq!(library.tasks.get(Kind::Trim).map(|task| task.total), Some(80));
    assert_eq!(library.video(Msg::Trim(10.0)), Vec::<Cmd>::new(), "one at a time");
    assert!(library.notice.is_some());
    let done = library.video(Msg::Trimmed(Ok("/lib/clip (trimmed).mp4".into())));
    assert!(matches!(&done[..], [Cmd::Open { .. }]), "read again: {done:?}");
    let notice = library.notice.clone().unwrap_or_default();
    assert!(notice.contains("clip (trimmed).mp4") && library.marks() == (None, None), "{notice}");
}

#[test]
fn a_trim_needs_a_part_and_says_how_it_ended() {
    let mut library = viewing("clip.mp4");
    drop(library.video(Msg::Mark(End::Start, 5.0)));
    drop(library.video(Msg::Mark(End::End, 4.0)));
    assert_eq!(library.video(Msg::Trim(10.0)), Vec::<Cmd>::new());
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("Mark where")));
    library.tasks.start(Kind::Trim, 10);
    drop(library.video(Msg::Trimmed(Err(STOPPED.to_owned()))));
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("Stopped")));
    assert!(!library.tasks.is_running(Kind::Trim));
    drop(library.video(Msg::Trimmed(Err("disk full".to_owned()))));
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("disk full")));
    library.tasks.start(Kind::Open, 0);
    assert_eq!(library.video(Msg::Trimmed(Ok("/lib/x.mp4".into()))), Vec::<Cmd>::new());
    assert!(library.noticed, "read again once the library is read");
    assert_eq!((tenths(-1.0), tenths(1.26)), (0, 13));
}

#[test]
fn being_muted_and_the_cut_stay_when_another_library_opens() {
    let mut library = viewing("clip.mp4");
    drop(library.video(Msg::Mute(true)));
    drop(library.video(Msg::Cut(Cut::Exact)));
    drop(library.video(Msg::Mark(End::Start, 1.0)));
    drop(library.on(crate::app::library::load::Msg::Open("/other".into()).into()));
    assert_eq!((library.video.muted, library.video.cut), (true, Cut::Exact));
    assert_eq!(library.video.start, None);
}
