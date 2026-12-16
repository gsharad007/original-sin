use sin_library::points::{Point, WIDTH};

use super::*;
use crate::app::library::browse;
use crate::app::library::testing::library;

/// A unit point leaning towards one of the first few directions.
fn towards(direction: usize, lean: f32) -> Vec<f32> {
    let mut numbers = vec![0.0; WIDTH];
    numbers[direction] = lean;
    numbers[WIDTH - 1] = lean.mul_add(-lean, 1.0).sqrt();
    numbers
}

/// A library of three photos, each looked at, leaning towards its own
/// direction by a different amount.
fn looked_at() -> Library {
    let mut library = library(&["beach.jpg", "dunes.jpg", "city.jpg"]);
    let entries = library.catalog.entries();
    let leans = [(0, 0.9), (0, 0.85), (1, 0.9)];
    let found: Vec<_> = entries
        .iter()
        .zip(leans)
        .map(|(entry, (direction, lean))| {
            (entry.facts.content, Point::new(&towards(direction, lean)))
        })
        .collect();
    library.points.extend(found);
    library
}

fn names(library: &Library) -> Vec<String> {
    let entries = library.catalog.entries();
    library.shown.iter().map(|&at| entries[at].name()).collect()
}

fn search(library: &mut Library, text: &str) -> Vec<Cmd> {
    library.on(browse::Msg::Search(text.into()).into())
}

#[test]
fn photos_not_yet_looked_at_are_looked_at_once() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    let commands = library.describe(Msg::Learn);
    let [Cmd::Look(look)] = commands.as_slice() else { panic!("{commands:?}") };
    assert_eq!(look.photos.len(), 2);
    assert!(library.tasks.is_running(Kind::Learn));
    let mut points = Points::default();
    let content = library.catalog.entries()[0].facts.content;
    points.extend([(content, Point::new(&towards(0, 1.0)))]);
    drop(library.describe(Msg::Learnt(Ok(points))));
    assert!(!library.tasks.is_running(Kind::Learn) && library.points.len() == 1);
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("Describe")));
    let again = library.describe(Msg::Learn);
    let [Cmd::Look(look)] = again.as_slice() else { panic!("again") };
    assert_eq!(look.photos.len(), 1, "only the photo not looked at");
    drop(library.describe(Msg::Learnt(Err("Stopped looking at photos.".into()))));
    assert_eq!(library.notice.as_deref(), Some("Stopped looking at photos."));
}

#[test]
fn nothing_is_looked_at_twice_or_without_a_library() {
    let mut library = looked_at();
    assert_eq!(library.describe(Msg::Learn), []);
    assert_eq!(library.notice.as_deref(), Some("Every photo has been looked at."));
    assert_eq!(Library::default().describe(Msg::Learn), []);
}

#[test]
fn describe_waits_for_photos_to_be_looked_at() {
    let mut library = library(&["a.jpg"]);
    assert_eq!(library.describe(Msg::Switch(true)), []);
    assert!(!library.by_description);
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("Learn to search")));
}

/// The library describing `sandy beach`, its point read.
fn describing_a_beach() -> Library {
    let mut library = looked_at();
    drop(search(&mut library, "sandy beach"));
    assert_eq!(names(&library), Vec::<String>::new(), "as words, nothing matches");
    let asked = library.describe(Msg::Switch(true));
    assert_eq!(asked, [Cmd::Read(Some("sandy beach".into()))]);
    assert_eq!(names(&library), Vec::<String>::new(), "what was shown stays until it is read");
    let read = |text: &str| Msg::Read { text: text.into(), point: towards(0, 1.0) };
    drop(library.describe(read("an old search")));
    assert!(library.description.is_none(), "a description no longer asked for is dropped");
    drop(library.describe(read("sandy beach")));
    library
}

#[test]
fn a_description_shows_the_photos_most_like_it_best_first() {
    let mut library = describing_a_beach();
    assert_eq!(names(&library), ["beach.jpg", "dunes.jpg"], "the city is far below the best");
    let same = search(&mut library, "sandy beach year:2024");
    assert_eq!(same, [], "the same words: no need to read");
    assert_eq!(names(&library), ["beach.jpg", "dunes.jpg"]);
    drop(search(&mut library, "sandy beach -dunes"));
    assert_eq!(names(&library), ["beach.jpg"], "filters still apply");
    assert_eq!(search(&mut library, "a city"), [Cmd::Read(Some("a city".into()))]);
    assert_eq!(library.describe(Msg::Switch(false)), [Cmd::Read(None)]);
    assert!(library.description.is_none());
}

#[test]
fn a_description_that_cannot_be_read_turns_describe_off() {
    let mut library = looked_at();
    drop(search(&mut library, "beach"));
    drop(library.describe(Msg::Switch(true)));
    drop(library.describe(Msg::Unread("the model is missing".into())));
    assert!(!library.by_description);
    assert_eq!(library.notice.as_deref(), Some("the model is missing"));
    assert_eq!(names(&library), ["beach.jpg"], "back to words");
}

#[test]
fn a_scene_shot_again_is_among_the_copies_and_look_alikes_once_looked_at() {
    let shots = [("beach.jpg", "10:00:00"), ("beach-2.jpg", "10:03:00"), ("city.jpg", "10:05:00")];
    let entries = shots.map(|(name, time)| {
        crate::app::library::testing::entry(name, &format!("2024:03:01 {time}"))
    });
    let mut library = Library { root: Some("/lib".into()), ..Library::default() };
    let catalog = sin_catalog::Catalog::new(entries.into(), sin_catalog::Albums::default());
    library.adopt(catalog, None);
    library.collection = sin_catalog::Collection::Duplicates;
    library.reselect();
    assert_eq!(names(&library), Vec::<String>::new(), "nothing looked at yet");
    let leans = [(0, 0.9), (0, 0.88), (1, 0.9)];
    let mut points = Points::default();
    let entries = library.catalog.entries();
    points.extend(entries.iter().zip(leans).map(|(entry, (direction, lean))| {
        (entry.facts.content, Point::new(&towards(direction, lean)))
    }));
    drop(library.describe(Msg::Learnt(Ok(points))));
    assert_eq!(names(&library), ["beach-2.jpg", "beach.jpg"]);
}
