use std::collections::BTreeMap;

use sin_catalog::Edit;
use sin_catalog::gpx::TrackPoint;
use sin_catalog::places::Town;
use sin_core::{Place, UtcSecond};

use super::*;
use crate::app::library::Field;
use crate::app::library::testing::{entry, library};

fn run(library: &mut Library, msg: Msg) -> Vec<Cmd> {
    library.tool(msg)
}

#[test]
fn export_asks_for_a_folder_then_names_each_file() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    assert_eq!(run(&mut library, Msg::Run(Tool::Export)), [Cmd::PickFolder(Purpose::Export)]);
    *library.draft_mut(Field::Template) = "{seq}-{name}".into();
    drop(run(&mut library, Msg::Format(Format::Png)));
    let commands = run(&mut library, Msg::Picked(Purpose::Export, "/out".into()));
    let [Cmd::Export { items, options, .. }] = &commands[..] else { panic!("export expected") };
    assert_eq!(items.len(), 2);
    assert!(
        items[0].file_name.starts_with("0001-")
            && std::path::Path::new(&items[0].file_name).extension().is_some_and(|e| e == "png")
    );
    assert_eq!(options.longest_side, Some(2048));
    assert!(library.tasks.is_running(Kind::Export));
    assert_eq!(run(&mut library, Msg::Run(Tool::Export)), Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("Exporting is already under way."));
    drop(run(&mut library, Msg::Finished(Kind::Export, "done".into())));
    assert_eq!((library.tasks.is_empty(), library.notice.as_deref()), (true, Some("done")));
}

#[test]
fn a_contact_sheet_uses_the_chosen_photos_in_order() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    library.selected = [library.shown[2], library.shown[0]].into();
    let commands = run(&mut library, Msg::Picked(Purpose::ContactSheet, "/out".into()));
    let [Cmd::Sheet { items, .. }] = &commands[..] else { panic!("sheet expected") };
    let order: Vec<_> = items.iter().map(|i| library.catalog.find(&i.relative)).collect();
    assert_eq!(order, [Some(library.shown[0]), Some(library.shown[2])]);
    assert_eq!(run(&mut library, Msg::Run(Tool::ContactSheet)), Vec::<Cmd>::new());
}

#[test]
fn a_track_places_photos_taken_along_it() {
    let mut library = library(&["a.jpg"]);
    assert_eq!(run(&mut library, Msg::Run(Tool::Geotag)), [Cmd::PickGpx]);
    let place = Place::try_new(45.0, 7.0, None).expect("place");
    let taken = library.catalog.entries()[0].facts.local.expect("dated");
    let at = UtcSecond::from_unix(taken.unix() - 3600);
    drop(run(&mut library, Msg::Track(Ok(Track::new(vec![TrackPoint { at, place }])))));
    *library.draft_mut(Field::Clock) = "1".into();
    let commands = run(&mut library, Msg::ApplyTrack);
    assert!(matches!(&commands[..], [Cmd::Write { items, .. }] if items.len() == 1));
    assert_eq!(library.catalog.entries()[0].meta.place, Some(place));
}

#[test]
fn unusable_tracks_are_explained() {
    let mut library = library(&["a.jpg"]);
    drop(run(&mut library, Msg::Track(Ok(Track::default()))));
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("no timed")));
    drop(run(&mut library, Msg::Track(Err("bad xml".into()))));
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("bad xml")));
    assert_eq!(run(&mut library, Msg::ApplyTrack), Vec::<Cmd>::new());
}

#[test]
fn picasa_stars_and_albums_are_taken_in() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    drop(run(&mut library, Msg::Run(Tool::Picasa)));
    let import = PicasaImport {
        folders: 1,
        edits: vec![("a.jpg".into(), vec![Edit::Favorite(true)]), ("gone.jpg".into(), vec![])],
        albums: BTreeMap::from([("Trip".to_owned(), vec!["b.jpg".into()])]),
    };
    let commands = run(&mut library, Msg::Picasa(Box::new(import)));
    assert_eq!(commands.len(), 2);
    assert_eq!(library.overview.favorites, 1);
    assert_eq!(library.catalog.albums.count("Trip"), 1);
    assert!(!library.tasks.is_running(Kind::Picasa));
}

#[test]
fn look_alikes_are_worked_out_then_shown() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    let commands = run(&mut library, Msg::Run(Tool::LookAlikes));
    let [Cmd::Analyse { photos, .. }] = &commands[..] else { panic!("analyse expected") };
    let same = VisualHash::from_bits(7);
    let found = photos.iter().map(|(_, content)| (*content, same)).collect();
    drop(run(&mut library, Msg::Looks(Ok(found))));
    assert_eq!((library.collection.clone(), library.shown.len()), (Collection::Duplicates, 2));
    assert_eq!(run(&mut library, Msg::Run(Tool::LookAlikes)), Vec::<Cmd>::new());
    drop(run(&mut library, Msg::Looks(Err("late".into()))));
    assert_ne!(library.notice.as_deref(), Some("late"), "from a search since dropped");
    library.tasks.start(Kind::LookAlikes, 0);
    drop(run(&mut library, Msg::Looks(Err("stopped".into()))));
    assert_eq!(library.notice.as_deref(), Some("stopped"));
}

/// Says the first photo was taken in Paris, and names the places.
fn taken_in_paris(library: &mut Library) {
    let place = Place::try_new(48.85, 2.35, None);
    library.catalog.replace_meta(0, sin_catalog::Meta { place, ..Default::default() });
    let town =
        Town { name: "Paris".into(), country: "France".into(), latitude: 48.85, longitude: 2.35 };
    drop(run(library, Msg::Places(Ok(Gazetteer::new(vec![town])))));
}

#[test]
fn a_photo_moved_or_added_has_its_place_named_at_once() {
    let mut library = library(&["a.jpg"]);
    taken_in_paris(&mut library);
    let sea = Edit::Place(Place::try_new(0.0, 0.0, None));
    drop(library.edit(crate::app::library::edit::Msg::Apply(sea)));
    assert_eq!(library.overview.countries, [], "no town is near");
    drop(library.undo());
    let place = Place::try_new(48.8, 2.3, None);
    let added = sin_core::Facts {
        place,
        ..sin_core::Facts::clone(&entry("b.jpg", "2024:01:01 10:00:00").facts)
    };
    assert!(library.add_file(added).is_some());
    library.recount();
    assert_eq!(library.overview.countries[0].count, 2);
}

#[test]
fn place_names_come_from_the_gazetteer() {
    let mut library = library(&["a.jpg"]);
    assert_eq!(run(&mut library, Msg::Run(Tool::NamePlaces)), [Cmd::Places]);
    taken_in_paris(&mut library);
    assert_eq!(library.overview.countries.len(), 1);
    drop(run(&mut library, Msg::Places(Err("offline".into()))));
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("offline")));
}

#[test]
fn opening_and_showing_files() {
    let mut library = library(&["day/a.jpg"]);
    assert_eq!(run(&mut library, Msg::Run(Tool::ShowInFolder)), [Cmd::OpenPath("/lib/day".into())]);
    assert_eq!(
        run(&mut library, Msg::Run(Tool::OpenFile)),
        [Cmd::OpenPath("/lib/day/a.jpg".into())]
    );
}

#[test]
fn what_could_not_be_kept_is_said_beside_what_was_found() {
    let mut library = library(&["a.jpg"]);
    library.notice = Some("Found 2 faces.".to_owned());
    drop(run(&mut library, Msg::Unkept("the disk is full".to_owned())));
    let said = library.notice.take().unwrap_or_default();
    assert!(said.starts_with("Found 2 faces. It could not be kept"), "{said}");
    assert!(said.ends_with(": the disk is full"), "{said}");
}

#[test]
fn a_tool_that_needs_a_folder_asks_for_the_one_it_is_for() {
    let mut library = library(&["a.jpg"]);
    for (tool, purpose) in
        [(Tool::ContactSheet, Purpose::ContactSheet), (Tool::Gallery, Purpose::Gallery)]
    {
        assert_eq!(run(&mut library, Msg::Run(tool)), [Cmd::PickFolder(purpose)]);
    }
}

#[test]
fn photos_are_compared_once_the_looks_of_each_are_known() {
    let mut photo = entry("a.jpg", "2024:03:01 10:00:00");
    let is_compared = |photo: &sin_catalog::Entry| {
        crate::app::library::testing::opened(vec![photo.clone()]).is_compared()
    };
    photo.facts.visual = None;
    assert!(!is_compared(&photo));
    photo.facts.visual = Some(sin_core::VisualHash::from_bits(1));
    assert!(is_compared(&photo));
}
