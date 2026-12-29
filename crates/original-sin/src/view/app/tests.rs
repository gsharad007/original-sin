use eframe::egui::{Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog, Collection, Flag, Label, Meta, Rating, Tag};
use sin_core::Place;

use super::*;
use crate::app::library::Field;
use crate::app::library::testing::entry;
use crate::app::library::{Status, Viewer};
use crate::app::tasks::Kind;
use crate::app::{drive, library as lib, map};

mod backup;
mod collage;
mod colours;
mod commands;
mod comparing;
mod describe;
mod effects;
mod events;
mod faces;
mod family;
mod finder;
mod fixed;
mod folders;
mod growing;
mod home;
mod import;
mod info;
mod judging;
mod keyed;
mod mapping;
mod menus;
mod newer;
mod ordered;
mod organise;
mod picks;
mod print;
mod prints;
mod reach;
mod rekeyed;
mod relatives;
mod remake;
mod restore;
mod retouch;
mod rights;
mod searching;
mod slideshow;
mod sorting;
mod stacks;
mod things;
mod trips;
mod video;
mod viewer;
mod worked;
mod writing;

struct State {
    app: App,
    gallery: Gallery,
    /// Every command the app asked the shell for.
    sent: Vec<crate::app::Cmd>,
}

fn harness(app: App) -> Harness<'static, State> {
    Harness::builder().with_size(egui::vec2(1280.0, 860.0)).build_ui_state(
        |ui, state: &mut State| {
            for msg in show(&state.app, &state.gallery, ui) {
                let commands = state.app.step(msg);
                state.sent.extend(commands);
            }
        },
        State { app, gallery: Gallery::default(), sent: Vec::new() },
    )
}

/// Clicks the control with this label, and lets the window answer.
fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

/// The app over an open library of these entries, in no album.
fn app_of(entries: Vec<sin_catalog::Entry>) -> App {
    App { library: crate::app::library::testing::opened(entries), ..App::default() }
}

/// Opens the event under this label, and sees its five photos shown.
fn browses_five(harness: &mut Harness<'static, State>, label: &str) {
    press(harness, label);
    let shown = &harness.state().app.library;
    assert!(matches!(shown.collection, Collection::Event(..)));
    assert_eq!(shown.shown.len(), 5);
}

/// The content of the library's first photo, `a.jpg`.
fn first_content(app: &App) -> sin_core::ContentHash {
    let a = app.library.catalog.find(std::path::Path::new("a.jpg")).expect("a");
    app.library.catalog.entries()[a].facts.content
}

/// The library of three photos, with no work under way.
fn idle_app() -> App {
    let mut app = library_app();
    app.library.tasks.finish(Kind::Export);
    app
}

/// The window over the app, with the tool under this label of the Tools
/// menu opened.
fn tool_opened(app: App, label: &str) -> Harness<'static, State> {
    let mut harness = harness(app);
    press_tool(&mut harness, label);
    harness
}

/// What has this label in the Tools menus, not in the bars and panels
/// around them.
fn tool<'a>(
    harness: &'a Harness<'static, State>,
    label: &'a str,
) -> Option<egui_kittest::Node<'a>> {
    let menus = egui::Rect::from_min_max(egui::pos2(200.0, 28.0), egui::pos2(1280.0, 800.0));
    harness.query_all_by_label(label).find(|node| menus.contains_rect(node.rect()))
}

/// Opens the Tools menu, and the one of its menus that has this label.
fn show_tool(harness: &mut Harness<'static, State>, label: &str) {
    press(harness, "Tools");
    for menu in ["Make", "Share", "Find", "Library", "Settings"] {
        tool(harness, menu).expect(menu).click();
        harness.run();
        if tool(harness, label).is_some() {
            return;
        }
    }
    panic!("{label} is in none of the menus");
}

/// Clicks the tool under this label, in whichever menu it is.
fn press_tool(harness: &mut Harness<'static, State>, label: &str) {
    show_tool(harness, label);
    tool(harness, label).expect(label).click();
    harness.run();
}

/// Points at the menu under this label, within the Tools menus.
fn hover_tool(harness: &mut Harness<'static, State>, label: &str) {
    show_tool(harness, label);
    tool(harness, label).expect(label).hover();
    harness.run();
}

/// Whether the app asked the shell for a command `wanted` takes.
fn asked_for(harness: &Harness<'static, State>, wanted: impl Fn(&crate::app::Cmd) -> bool) -> bool {
    harness.state().sent.iter().any(wanted)
}

fn rich_meta() -> Meta {
    Meta {
        rating: Rating::new(4).expect("rating"),
        flag: Flag::Picked,
        label: Some(Label::Green),
        favorite: true,
        tags: Tag::parse("Places/France").into_iter().collect(),
        caption: Some("Sea".into()),
        place: Place::try_new(48.85, 2.35, None),
        people: vec![sin_catalog::Face { name: "Ada".into(), area: None }],
        ..Meta::default()
    }
}

/// A library of three photos, the first richly described, in an album.
fn library_app() -> App {
    let mut entries =
        vec![entry("a.jpg", "2024:03:01 10:00:00"), entry("b.jpg", "2024:03:02 10:00:00")];
    entries.push(entry("trip/c.mp4", "2023:07:01 10:00:00"));
    entries[0].meta = rich_meta();
    let mut albums = Albums::default();
    albums.add("Trip", [std::path::Path::new("a.jpg")]);
    albums.save_search("Best", "rating>=4");
    let mut app = App::default();
    app.library.root = Some("/lib".into());
    app.library.adopt(Catalog::new(entries, albums), None);
    app.library.track = Some(sin_catalog::gpx::Track::default());
    app.library.tasks.start(Kind::Export, 3);
    app.library.tasks.progress(Kind::Export, 1, 3);
    app.library.notice = Some("Hello".into());
    app.library.tasks.add(Kind::Save, 2);
    app
}

#[test]
fn the_library_shows_collections_grid_and_details() {
    let mut harness = harness(library_app());
    harness.get_by_label("All photos   3");
    harness.get_by_label("Exporting");
    harness.get_by_label("Hello");
    harness.get_by_label("Camera");
    press(&mut harness, "Albums");
    harness.get_by_label("Trip   1");
    harness.get_by_label("\u{2665} Favourites   1").click();
    harness.run();
    assert_eq!(harness.state().app.library.collection, Collection::Favorites);
}

#[test]
fn clicking_and_keys_choose_and_judge_photos() {
    let mut harness = harness(library_app());
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.key_press(Key::Num3);
    harness.run();
    let focus = harness.state().app.library.focus.expect("focus");
    assert_eq!(harness.state().app.library.catalog.entries()[focus].meta.rating.stars(), 3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    assert_eq!(harness.state().app.library.selected.len(), 3);
    harness.key_press(Key::Escape);
    harness.key_press(Key::P);
    harness.key_press(Key::Num6);
    harness.key_press(Key::F);
    harness.key_press(Key::R);
    harness.key_press(Key::End);
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().app.library.viewer.is_some());
}

#[test]
fn every_tab_of_the_collections_opens_and_shows_its_collection() {
    let mut harness = harness(library_app());
    press(&mut harness, "March   2");
    assert_eq!(harness.state().app.library.collection, Collection::Month(2024, 3));
    press(&mut harness, "2024   2");
    assert_eq!(harness.state().app.library.collection, Collection::Year(2024));
    let tabs = [("Searches", "Best"), ("Folders", "trip   1"), ("Tags", "France   1")];
    for (tab, row) in tabs.into_iter().chain([("People", "Ada   1"), ("Cameras", "Blurry   0")]) {
        press(&mut harness, tab);
        press(&mut harness, row);
    }
    press(&mut harness, "Copies and look-alikes");
    assert_eq!(harness.state().app.library.collection, Collection::Duplicates);
}

#[test]
fn places_list_countries_and_their_towns() {
    let mut app = library_app();
    let town = sin_catalog::places::Town {
        name: "Paris".into(),
        country: "France".into(),
        latitude: 48.85,
        longitude: 2.35,
    };
    let catalog = app.library.catalog.clone();
    app.library.adopt(catalog, Some(sin_catalog::places::Gazetteer::new(vec![town])));
    let mut harness = harness(app);
    for row in ["Places", "Paris   1"] {
        harness.get_by_label(row).click();
        harness.run();
    }
    let town = Collection::Town("France".into(), "Paris".into());
    assert_eq!(harness.state().app.library.collection, town);
    harness.get_by_label("France   1").click();
    harness.run();
    assert_eq!(harness.state().app.library.collection, Collection::Country("France".into()));
}

#[test]
fn the_view_menu_sorts_by_what_is_picked() {
    let mut harness = harness(library_app());
    press(&mut harness, "View");
    press(&mut harness, "Name");
    assert_eq!(harness.state().app.library.sort.key, sin_catalog::SortKey::Name);
}

#[test]
fn thumbnails_made_ahead_show_how_far_they_have_got() {
    let mut harness = harness(App::default());
    assert!(harness.query_by_label_contains("Making thumbnails").is_none());
    harness.state_mut().app.library.tasks.progress(Kind::Thumbnails, 1, 4);
    harness.run();
    harness.get_by_label("Making thumbnails");
    harness.get_by_label("1 of 4");
    harness.get_by_label("Stop").click();
    harness.run();
    let stop = |c: &crate::app::Cmd| {
        matches!(c, crate::app::Cmd::Library(lib::Cmd::Stop(Kind::Thumbnails)))
    };
    assert!(asked_for(&harness, stop));
    harness.get_by_label("Stopping\u{2026}");
}

#[test]
fn the_status_line_shows_the_first_task_and_the_rest_on_asking() {
    let mut harness = harness(library_app());
    harness.get_by_label("Exporting");
    harness.get_by_label("1 of 3");
    assert!(harness.query_by_label("Saving changes").is_none());
    harness.get_by_label("Hello");
    press(&mut harness, "Dismiss");
    assert!(harness.state().app.library.notice.is_none());
    harness.get_by_label("1 more").click();
    harness.run();
    harness.get_by_label("Saving changes");
    harness.get_by_label("0 of 2");
}

#[test]
fn the_thumbnail_cache_shows_what_it_holds_and_takes_a_limit() {
    let mut app = library_app();
    app.library.thumb_usage = Some(sin_imaging::thumbs::Usage { files: 1200, bytes: 20 << 20 });
    let mut harness = harness(app);
    hover_tool(&mut harness, "Thumbnail cache");
    harness.get_by_label("Holds 20.0 MB in 1,200 thumbnails");
    harness.get_by_label("At most 512 MB").click();
    harness.run();
    assert_eq!(harness.state().app.library.thumb_limit, 512 << 20);
}

#[test]
fn undo_and_redo_from_the_toolbar_and_keys() {
    let mut harness = focused_on_a();
    harness.key_press(Key::F);
    harness.run();
    assert!(!a_meta(&harness).favorite);
    harness.get_by_label("Undo").click();
    harness.run();
    assert!(a_meta(&harness).favorite);
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert!(!a_meta(&harness).favorite);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert!(a_meta(&harness).favorite);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    harness.run();
    assert!(!a_meta(&harness).favorite);
}

#[test]
fn camera_details_show_once_read() {
    let mut harness = focused_on_a();
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label("Reading\u{2026}");
    let mut histogram = sin_imaging::picture::Histogram {
        red: [1; 256],
        green: [2; 256],
        blue: [3; 256],
        luma: [4; 256],
    };
    histogram.luma[128] = 9;
    tell_details(&mut harness, ("ISO", "200"), Some(histogram));
    harness.get_by_label("200");
}

/// Has the app read this of the first photo's file.
fn tell_details(
    harness: &mut Harness<'static, State>,
    (name, value): (&str, &str),
    histogram: Option<sin_imaging::picture::Histogram>,
) {
    let fields = vec![(name.to_owned(), value.to_owned())];
    let develop = sin_catalog::Develop::default();
    let details = lib::Details { path: "a.jpg".into(), develop, fields, histogram };
    drop(harness.state_mut().app.step(lib::tools::Msg::Details(Box::new(details)).into()));
    harness.run();
}

#[test]
fn opening_failed_and_closed_libraries_explain_themselves() {
    let mut app = App::default();
    app.library.status = Status::Opening;
    app.library.tasks.start(Kind::Open, 4);
    app.library.tasks.progress(Kind::Open, 2, 4);
    let mut harness = harness(app);
    harness.get_by_label("Opening your library");
    harness.get_by_label("2 of 4 files");
    assert!(harness.query_by_label("Reading the library").is_none(), "shown once, not twice");
    harness.state_mut().app.library.status = Status::Failed("gone".into());
    harness.run();
    harness.get_by_label("Try again").click();
    harness.run();
    harness.state_mut().app.library.status = Status::Closed;
    harness.run();
    harness.get_by_label("Choose library folder\u{2026}");
}

#[test]
fn the_map_draws_clusters_and_fits_on_first_sight() {
    let mut app = library_app();
    app.tab = Tab::Map;
    let mut harness = harness(app);
    harness.run();
    assert!(harness.state().app.map.fitted);
    harness.get_by_label("Fit photos").click();
    harness.run();
    drop(harness.state_mut().app.step(map::Msg::Server("https://t/{z}/{x}/{y}".into()).into()));
    harness.run();
}

/// A file dropped on the window from a file manager.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not read".into())
    }
}

#[test]
fn a_dropped_photo_opens_and_a_visit_can_be_left() {
    let setup = crate::model::Setup { library: Some("/lib".into()), ..crate::model::Setup::new() };
    let mut harness =
        harness(App::new(crate::model::Model::new(crate::model::Screen::Setup(setup))));
    let photo = std::path::PathBuf::from("/elsewhere/b.jpg");
    harness.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(photo.clone())));
    harness.run_steps(2);
    assert_eq!(harness.state().app.opening, Some(photo));
    assert_eq!(harness.state().app.visiting, Some("/elsewhere".into()));
    harness.get_by_label(&format!("Looking at {}", std::path::Path::new("/elsewhere").display()));
    harness.get_by_label("Back to your library").click();
    harness.run_steps(2);
    assert!(harness.state().app.visiting.is_none());
    assert_eq!(harness.state().app.library.root, Some("/lib".into()));
}

#[test]
fn another_library_is_chosen_even_after_an_import() {
    let request = merge::ScanRequest::new("/gone".into(), "/takeout".into());
    let copying = merge::Screen::Absolving(merge::Absolving::new(request, vec![]));
    let mut app = App::new(merge::Model::new(copying));
    drop(app.step(merge::Msg::Absolved(vec![]).into()));
    app.tab = Tab::Library;
    app.library.status = Status::Failed("not there".into());
    let mut harness = harness(app);
    press(&mut harness, "Choose another folder\u{2026}");
    let asks = |command: &crate::app::Cmd| {
        matches!(command, crate::app::Cmd::Merge(merge::Cmd::PickFolder(merge::Side::Library)))
    };
    assert!(harness.state().sent.iter().any(asks));
}

#[test]
fn what_is_dropped_on_the_import_page_is_taken_wherever_the_pointer_was() {
    let folder = tempfile::tempdir().expect("temp");
    let zip = folder.path().join("takeout-001.zip");
    let mut harness = harness(App { tab: Tab::Import, ..App::default() });
    let mut drop_on = |path: &std::path::Path| {
        harness.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(path.into())));
        harness.run_steps(2);
        let setup = harness.state().app.merge.setup_snapshot();
        (setup.library, setup.takeout)
    };
    assert_eq!(drop_on(&zip), (None, Some(zip.clone())), "a zip is no library");
    let library = Some(folder.path().to_path_buf());
    assert_eq!(drop_on(folder.path()), (library, Some(zip)), "the library comes first");
}

#[test]
fn a_visit_without_a_library_offers_to_choose_one() {
    let mut app = App::default();
    drop(app.open_path("/elsewhere/b.jpg".into(), false));
    let mut harness = harness(app);
    harness.get_by_label("Choose your library\u{2026}").click();
    harness.run_steps(2);
    let asked = asked_for(&harness, |command| {
        matches!(
            command,
            crate::app::Cmd::Merge(crate::model::Cmd::PickFolder(crate::model::Side::Library))
        )
    });
    assert!(asked, "the folder picker is asked for");
}

/// The library with its richly described first photo in focus.
fn focused_on_a() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(Kind::Export);
    let mut harness = harness(app);
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    harness
}

fn a_meta(harness: &Harness<'static, State>) -> Meta {
    let library = &harness.state().app.library;
    let a = library.catalog.entries().iter().find(|e| e.name() == "a.jpg");
    a.map(|e| e.meta.clone()).unwrap_or_default()
}
