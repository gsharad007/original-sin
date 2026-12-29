//! What the dialog does with what a file says, and why it may refuse.

use std::path::Path;

use sin_catalog::{Making, Original};
use sin_output::export::Format;
use sin_output::record;

use super::plan::DAMAGED;
use super::*;
use crate::app::library::testing::library;
use crate::app::tasks::Kind;

/// The dialog on a file from elsewhere that says this of itself, in a
/// library of these.
fn read(names: &[&str], making: Making) -> Library {
    let mut library = library(names);
    drop(library.remake(Msg::Open));
    assert!(matches!(&library.remake(Msg::Choose)[..], [Cmd::PickMade(_)]));
    let told = Ok(Some(Told { making, said: None }));
    let file = "/out/Rome.jpg".into();
    let commands = library.remake(Msg::Read(Box::new(Found { file, told, music: None })));
    assert_eq!(commands, []);
    library
}

/// The original of this name as the made-up library holds it.
fn original(name: &str) -> Original {
    let library = library(&[name]);
    Original::whole(Path::new(name), library.catalog.entries()[0].facts.content)
}

fn copy_of(name: &str) -> Making {
    record::copy(original(name), (Format::Jpeg { quality: 90 }, None, None))
}

fn ready(library: &Library) -> Result<&str, &str> {
    let remaking = library.remaking.as_ref().expect("the dialog");
    remaking.ready.as_deref().map_err(String::as_str)
}

#[test]
fn the_file_in_view_is_read_and_made_again_only_on_a_yes() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.focus = Some(0);
    let asking = Asking { file: Some("/lib/a.jpg".into()), music: None };
    assert_eq!(library.remake(Msg::Open), [Cmd::ReadMaking(asking)]);
    assert_eq!(ready(&library), Err(READING));
    let mut library = read(&["trip/a.jpg", "b.jpg"], copy_of("trip/a.jpg"));
    assert_eq!(ready(&library), Ok("/out"));
    assert!(!library.tasks.is_running(Kind::Export), "nothing starts by itself");
    let commands = library.remake(Msg::Make);
    let [Cmd::Export { items, options, .. }] = &commands[..] else { panic!("{commands:?}") };
    let item = (items[0].relative.as_path(), items[0].file_name.as_str());
    assert_eq!(item, (Path::new("trip/a.jpg"), "Rome.jpg"));
    assert_eq!(options.folder, Path::new("/out"));
    assert!(library.remaking.is_none() && library.tasks.is_running(Kind::Export));
    assert_eq!(library.remake(Msg::Make), [], "once");
}

#[test]
fn an_original_is_found_by_its_bytes_whatever_it_is_called_now() {
    let renamed = Original { name: "IMG_1.jpg".into(), ..original("a.jpg") };
    let making = Making { originals: vec![renamed], ..copy_of("a.jpg") };
    let mut library = read(&["a.jpg", "b.jpg"], making);
    let commands = library.remake(Msg::Make);
    assert!(
        matches!(&commands[..], [Cmd::Export { items, .. }] if items[0].relative == Path::new("a.jpg"))
    );
}

#[test]
fn of_files_all_alike_the_one_still_called_the_same_is_the_original() {
    let from = |name: &str| {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
        let mut entries = library.catalog.entries().to_vec();
        let content = entries[1].facts.content;
        for entry in &mut entries {
            entry.facts.content = content;
        }
        library.adopt(sin_catalog::Catalog::new(entries, sin_catalog::Albums::default()), None);
        let mut told = Told { making: copy_of("b.jpg"), said: None };
        told.making.originals[0].name = name.into();
        let plan = library.plan((Path::new("/out/Rome.jpg"), &told), None).expect("all there");
        let Cmd::Export { items, .. } = plan.command else { panic!("a copy") };
        items[0].relative.clone()
    };
    assert_eq!(
        ["b.jpg", "c.jpg", "gone.jpg"].map(from),
        ["b.jpg", "c.jpg", "a.jpg"].map(PathBuf::from)
    );
}

#[test]
fn originals_that_are_not_here_are_named_and_nothing_is_made() {
    let gone = ["1.jpg", "2.jpg", "3.jpg", "4.jpg", "5.jpg"].map(original);
    let making = Making { originals: gone.into(), ..copy_of("a.jpg") };
    let mut library = read(&["a.jpg"], making);
    let why = ready(&library).expect_err("missing").to_owned();
    assert!(why.starts_with("Not in this library now: 1.jpg, 2.jpg, 3.jpg and 2 more."), "{why}");
    let three =
        Making { originals: ["1.jpg", "2.jpg", "3.jpg"].map(original).into(), ..copy_of("a.jpg") };
    let of_three = ready(&read(&["a.jpg"], three)).expect_err("missing").to_owned();
    assert!(of_three.starts_with("Not in this library now: 1.jpg, 2.jpg, 3.jpg. "), "{of_three}");
    assert_eq!(library.remake(Msg::Make), []);
    assert_eq!(ready(&library), Err(&*why), "the dialog stays");
    library.folders = vec![("trip".into(), false)];
    library.adopt(self::library(&["trip/1.jpg"]).catalog, None);
    let away = Making { originals: vec![original("trip/1.jpg")], ..copy_of("a.jpg") };
    let told = Ok(Some(Told { making: away, said: None }));
    drop(library.remake(Msg::Read(Box::new(Found { file: "x.jpg".into(), told, music: None }))));
    assert!(ready(&library).is_err(), "its disk is not plugged in");
}

#[test]
fn a_record_that_cannot_be_read_in_part_makes_nothing() {
    let mut library = read(&["a.jpg"], Making { damaged: true, ..copy_of("a.jpg") });
    assert_eq!(ready(&library), Err(DAMAGED));
    assert_eq!(library.remake(Msg::Make), []);
}

#[test]
fn a_file_that_does_not_say_or_says_what_makes_no_sense_is_refused() {
    let mut dialog = read(&["a.jpg"], Making::new("hologram", vec![original("a.jpg")]));
    assert_eq!(ready(&dialog), Err("It was made in a way this version does not know."));
    for what in ["HDR", "Panorama", "trimmed video", "print 2", "copy", "contact sheet"] {
        let one = read(&["a.jpg"], Making::new(what, vec![original("a.jpg")]));
        assert!(ready(&one).is_err(), "{what} of one photo with nothing set");
    }
    let found = |told| Msg::Read(Box::new(Found { file: "x.jpg".into(), told, music: None }));
    drop(dialog.remake(found(Ok(None))));
    assert_eq!(ready(&dialog), Err(SILENT));
    drop(dialog.remake(found(Err("x.jpg: gone".into()))));
    assert_eq!(ready(&dialog), Err("x.jpg: gone"));
    drop(dialog.remake(Msg::Close));
    drop(dialog.remake(found(Ok(None))));
    assert!(dialog.remaking.is_none(), "an answer that comes late opens nothing");
    dialog.focus = Some(0);
    drop(dialog.remake(Msg::Open));
    drop(dialog.remake(found(Ok(None))));
    assert_eq!(ready(&dialog), Err(READING), "nor stands in for the file now asked about");
}

#[test]
fn a_slideshow_waits_for_the_very_music_it_was_made_with() {
    let tune = Original::whole(Path::new("tune.mp3"), ContentHash::from_bytes([7; 32]));
    let making = Making::new("slideshow", vec![original("a.jpg"), tune.with("Use", &"music")]);
    let making = making.with("Size", &"1920x1080").with("Seconds", &4);
    let mut library = read(&["a.jpg"], making.with("Fade", &true).with("Zoom", &false));
    let lacks = |library: &Library| {
        library.remaking.as_ref().and_then(|remaking| remaking.wants_music().map(str::to_owned))
    };
    assert_eq!(lacks(&library).as_deref(), Some("tune.mp3"));
    assert!(ready(&library).expect_err("no music").contains("tune.mp3"));
    assert_eq!(library.remake(Msg::FindMusic), [Cmd::FindMusic]);
    drop(library.remake(Msg::Heard("other.mp3".into(), ContentHash::from_bytes([8; 32]))));
    assert_eq!(ready(&library), Err(OTHER));
    drop(library.remake(Msg::Heard("/m/tune.mp3".into(), ContentHash::from_bytes([7; 32]))));
    assert_eq!((lacks(&library), ready(&library)), (None, Ok("Slideshows, in the library")));
    let commands = library.remake(Msg::Make);
    let [Cmd::Slideshow(showing)] = &commands[..] else { panic!("{commands:?}") };
    assert_eq!(showing.options.music.as_deref(), Some(Path::new("/m/tune.mp3")));
    assert_eq!(library.tasks.get(Kind::Slideshow).map(|task| task.total), Some(2));
}

#[test]
fn the_progress_counts_the_steps_the_work_takes() {
    let names = ["a.jpg", "b.jpg", "c.jpg"];
    let steps = |making, kind| {
        let mut library = read(&names, making);
        assert_eq!(ready(&library), Ok("Beside a.jpg"));
        drop(library.remake(Msg::Make));
        library.tasks.get(kind).map(|task| task.total)
    };
    let of_all = |what| Making::new(what, names.map(original).to_vec());
    assert_eq!(steps(of_all("HDR"), Kind::Merge), Some(6), "each is read, then blended");
    assert_eq!(steps(of_all("Panorama"), Kind::Stitch), Some(6));
    let part = original("a.jpg").with("From", &3.0).with("Until", &5.0);
    let part = Making::new("trimmed video", vec![part]).with("Cut", &"quick");
    assert_eq!(steps(part, Kind::Trim), Some(20), "two seconds, by tenths");
}

#[test]
fn with_no_file_in_view_or_no_library_it_asks_or_does_nothing() {
    let mut library = library(&["a.jpg"]);
    library.focus = None;
    assert_eq!((library.remake(Msg::Open), ready(&library)), (vec![], Err(CHOOSE)));
    library.slideshowing.options.music = Some("/m/tune.mp3".into());
    let asking = Asking { file: None, music: Some("/m/tune.mp3".into()) };
    assert_eq!(library.remake(Msg::Choose), [Cmd::PickMade(asking)]);
    let mut closed = Library::default();
    assert_eq!(closed.remake(Msg::Open), []);
    assert!(closed.remaking.is_none());
}
