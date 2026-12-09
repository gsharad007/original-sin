use eframe::egui::{Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog, Collection, Flag, Label, Meta, Rating, Tag};
use sin_core::Place;

use super::*;
use crate::app::library::testing::entry;
use crate::app::library::{Status, Viewer};
use crate::app::tasks::Kind;
use crate::app::{drive, library as lib, map};

mod backup;
mod collage;
mod colours;
mod describe;
mod effects;
mod events;
mod faces;
mod folders;
mod judging;
mod organise;
mod print;
mod retouch;
mod rights;
mod things;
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
    harness.get_by_label("Caption");
    harness.get_by_label("Trip   1");
    harness.get_by_label("Timeline").click();
    harness.run();
    harness.get_by_label("♥ Favourites   1").click();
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
fn every_sidebar_section_opens_and_shows_its_collection() {
    let mut harness = harness(library_app());
    for empty in ["Places (", "Cameras (", "Events ("] {
        assert!(harness.query_by_label_contains(empty).is_none(), "{empty} is left out");
    }
    for header in ["Saved searches (", "Folders (", "Tags (", "People ("] {
        harness.get_by_label_contains(header).click();
        harness.run();
    }
    harness.get_by_label("2024   2").click();
    harness.run();
    harness.get_by_label("March   2").click();
    harness.run();
    assert_eq!(harness.state().app.library.collection, Collection::Month(2024, 3));
    for row in ["Best", "trip   1", "Ada   1", "Whole year   2", "Copies and look-alikes"] {
        harness.get_by_label(row).click();
        harness.run();
    }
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
    for row in ["Places (1)", "France   1", "Paris   1"] {
        harness.get_by_label(row).click();
        harness.run();
    }
    let town = Collection::Town("France".into(), "Paris".into());
    assert_eq!(harness.state().app.library.collection, town);
    harness.get_by_label("Whole country   1").click();
    harness.run();
    assert_eq!(harness.state().app.library.collection, Collection::Country("France".into()));
}

#[test]
fn the_order_box_sorts_by_what_is_picked() {
    let mut harness = harness(library_app());
    harness.get_by_role(Role::ComboBox).click();
    harness.run();
    harness.get_by_label("Name").click();
    harness.run();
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
    assert!(harness.state().sent.iter().any(stop));
    harness.get_by_label("Stopping…");
}

#[test]
fn the_status_line_shows_the_first_task_and_the_rest_on_asking() {
    let mut harness = harness(library_app());
    harness.get_by_label("Exporting");
    harness.get_by_label("1 of 3");
    assert!(harness.query_by_label("Saving changes").is_none());
    harness.get_by_label("Hello");
    harness.get_by_label("✖").click();
    harness.run();
    assert!(harness.state().app.library.notice.is_none());
    harness.get_by_label("1 more").click();
    harness.run();
    harness.get_by_label("Saving changes");
    harness.get_by_label("0 of 2");
}

#[test]
fn the_thumbnail_cache_shows_what_it_holds_and_takes_a_limit() {
    let mut app = library_app();
    app.library.thumb_usage = Some(sin_library::thumbs::Usage { files: 1200, bytes: 20 << 20 });
    let mut harness = harness(app);
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label("Thumbnail cache").hover();
    harness.run();
    harness.get_by_label("Holds 20.0 MB in 1,200 thumbnails");
    harness.get_by_label("At most 512 MB").click();
    harness.run();
    assert_eq!(harness.state().app.library.thumb_limit, 512 << 20);
}

#[test]
fn the_photo_and_tools_menus_send_their_commands() {
    let mut harness = harness(library_app());
    harness.get_by_role_and_label(Role::Button, "b.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Pick (P)").click();
    harness.run();
    let b = harness.state().app.library.catalog.entries().iter().position(|e| e.name() == "b.jpg");
    let flag = b.map(|at| harness.state().app.library.catalog.entries()[at].meta.flag);
    assert_eq!(flag, Some(Flag::Picked));
    let mut harness = self::harness(library_app());
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Export settings").hover();
    harness.run();
    harness.get_by_label("Find copies and look-alikes").click();
    harness.run();
    assert!(harness.state().app.library.tasks.is_running(Kind::LookAlikes));
}

#[test]
fn the_photo_menu_rates_and_opens_the_editor() {
    let mut harness = focused_on_a();
    harness.get_by_role_and_label(Role::Button, "a.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Rating").hover();
    harness.run();
    harness.get_by_label("★★★ (3)").click();
    harness.run();
    assert_eq!(Some(a_meta(&harness).rating), Rating::new(3));
    harness.get_by_role_and_label(Role::Button, "a.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Edits").hover();
    harness.run();
    harness.get_by_label("Edit in viewer (E)").click();
    harness.run();
    assert!(harness.state().app.library.viewer.is_some());
}

#[test]
fn the_export_format_is_chosen_in_its_settings() {
    let mut harness = focused_on_a();
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Export settings").hover();
    harness.run();
    harness.get_by_label("PNG").click();
    harness.run();
    assert_eq!(harness.state().app.library.format, sin_library::export::Format::Png);
}

#[test]
fn a_web_gallery_is_titled_in_its_settings_and_asks_where_to_go() {
    let mut harness = focused_on_a();
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Sharing settings").hover();
    harness.run();
    harness.get_by_label_contains("Title of web galleries and Drive folders");
    harness.get_by_label("Make a web gallery…").click();
    harness.run();
    let asked = harness.state().sent.iter().any(|command| {
        matches!(
            command,
            crate::app::Cmd::Library(lib::Cmd::PickFolder(lib::tools::Purpose::Gallery))
        )
    });
    assert!(asked, "sent {:?}", harness.state().sent);
}

#[test]
fn videos_open_in_the_system_player_from_the_viewer() {
    let mut app = library_app();
    app.library.tasks.finish(Kind::Export);
    let clip = app.library.catalog.entries().iter().position(|e| e.name() == "c.mp4");
    drop(app.step(lib::viewer::Msg::Open(clip.expect("the clip")).into()));
    let mut harness = harness(app);
    harness.run();
    harness.get_by_label("▶ Play").click();
    harness.run();
    let opened = harness.state().sent.iter().any(|command| {
        let wanted = |path: &std::path::Path| path.ends_with("trip/c.mp4");
        matches!(command, crate::app::Cmd::Library(lib::Cmd::OpenPath(path)) if wanted(path))
    });
    assert!(opened, "sent {:?}", harness.state().sent);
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

#[test]
fn the_info_panel_judges_the_photo() {
    let mut harness = focused_on_a();
    // Each button shows a tooltip once hovered; in this order no tooltip
    // covers the next button.
    for control in ["Ada  ✖", "Clear place", "✖ Reject", "⟳", "♥", "★"] {
        harness.get_all_by_label(control).next().expect(control).click();
        harness.run();
    }
    let meta = a_meta(&harness);
    assert!(!meta.favorite && meta.flag == Flag::Rejected && meta.place.is_none(), "{meta:?}");
    assert_eq!(meta.people, [] as [sin_catalog::Face; 0]);
    assert_ne!(meta.rating.stars(), 4);
    harness.get_all_by_label("■").next().expect("label").click();
    harness.run();
    assert_ne!(a_meta(&harness).label, Some(Label::Green));
}

#[test]
fn the_info_panel_files_and_places_the_photo() {
    let mut harness = focused_on_a();
    let controls = ["Places/France  ✖", "Trip  ✖", "+ Trip", "Type coordinates", "Set place"];
    for control in controls.into_iter().chain(["Geotag from track"]) {
        harness.get_by_label(control).click();
        harness.run();
    }
    assert!(a_meta(&harness).tags.is_empty());
    harness.get_by_label("⬇").click();
    harness.run();
    assert!(!harness.state().app.library.sort.descending);
    harness.get_by_label("Save search").click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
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
    harness.get_by_label("Camera details").click();
    harness.run();
    harness.get_by_label("Reading…");
    let mut histogram = sin_library::picture::Histogram {
        red: [1; 256],
        green: [2; 256],
        blue: [3; 256],
        luma: [4; 256],
    };
    histogram.luma[128] = 9;
    let path = "a.jpg".into();
    let fields = vec![("ISO".to_owned(), "200".to_owned())];
    let develop = sin_catalog::Develop::default();
    let details = lib::Details { path, develop, fields, histogram: Some(histogram) };
    drop(harness.state_mut().app.step(lib::tools::Msg::Details(Box::new(details)).into()));
    harness.run();
    harness.get_by_label("200");
}

#[test]
fn dates_are_fixed_from_the_tools_menu() {
    let mut harness = focused_on_a();
    harness.state_mut().app.library.drafts.taken = "2001-02-03 04:05".into();
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Fix dates").hover();
    harness.run();
    harness.get_by_label("Set chosen photos").click();
    harness.run();
    let taken = a_meta(&harness).taken.map(|t| t.to_string());
    assert_eq!(taken.as_deref(), Some("2001-02-03 04:05:00"));
}

#[test]
fn the_viewer_compares_up_to_four_photos() {
    let mut app = library_app();
    app.library.selected = app.library.shown.iter().copied().collect();
    let first = app.library.shown[0];
    drop(app.step(lib::viewer::Msg::Open(first).into()));
    let mut harness = harness(app);
    harness.get_by_label("Compare").click();
    harness.run();
    let compared = harness.state().app.library.viewer.as_ref().map(|v| v.compare.len());
    assert_eq!(compared, Some(2));
}

#[test]
fn the_toolbar_fits_beside_the_info_panel() {
    let mut harness = focused_on_a();
    for _ in 0..5 {
        harness.run();
    }
    let edge = harness.get_all_by_label("Resize panel").map(|n| n.rect().min.x).fold(0.0, f32::max);
    assert!(edge > 800.0, "the info panel grew to start at {edge}");
    for control in ["Tools", "Save search", "⬇"] {
        assert!(harness.get_by_label(control).rect().max.x <= edge, "{control} is hidden");
    }
    for role in [Role::ComboBox, Role::Slider] {
        assert!(harness.get_by_role(role).rect().max.x <= edge, "{role:?} is hidden");
    }
    let rows = ["Tools", "⬇"].map(|control| harness.get_by_label(control).rect().center().y);
    assert!((rows[0] - rows[1]).abs() < 4.0, "the toolbar is one row: {rows:?}");
}

#[test]
fn the_viewer_steps_zooms_and_compares() {
    let mut app = library_app();
    let first = app.library.shown[0];
    app.library.viewer = Some(Viewer::new(first));
    let mut harness = harness(app);
    harness.get_by_label("Compare").click();
    harness.run();
    harness.get_by_label("100%").click();
    harness.run();
    harness.key_press(Key::Plus);
    harness.key_press(Key::ArrowRight);
    harness.key_press(Key::Space);
    harness.run();
    assert!(harness.state().app.library.viewer.as_ref().is_some_and(|v| v.slideshow.is_some()));
    harness.get_by_label("⬅ Back").click();
    harness.run();
    assert!(harness.state().app.library.viewer.is_none());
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
    harness.get_by_label("Choose library folder…");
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

#[test]
fn import_offers_devices_and_google_drive() {
    let mut app = App { tab: Tab::Import, ..App::default() };
    let folder = sin_library::devices::Place::Folder("/media/cam/DCIM".into());
    app.devices = vec![sin_library::devices::Device { name: "Camera".into(), place: folder }];
    let mut harness = harness(app);
    harness.get_by_label("📷  Camera").click();
    harness.run();
    assert_eq!(harness.state().app.merge.setup_snapshot().takeout, Some("/media/cam/DCIM".into()));
    harness.get_by_label("Google Drive").click();
    harness.run();
    harness.get_by_label("Sign in with Google…");
}

#[test]
fn a_windows_phone_is_copied_from_and_says_how_it_went() {
    let mut app = App { tab: Tab::Import, ..App::default() };
    let place = sin_library::devices::Place::Portable(pixel_route());
    app.devices = vec![sin_library::devices::Device { name: "Pixel 8".into(), place }];
    let mut harness = harness(app);
    harness.get_by_label("📷  Pixel 8").click();
    harness.run_steps(3);
    harness.get_by_label("Copying 0 of 0 from Pixel 8…");
    let mut staged = sin_library::devices::portable::Staged { stopped: true, ..Default::default() };
    staged.failed.push("a.jpg: It is locked.".into());
    drop(harness.state_mut().app.step(crate::app::phone::Msg::Copied(Ok(staged)).into()));
    harness.run();
    harness.get_by_label("a.jpg: It is locked.");
    let failed = crate::app::phone::Msg::Copied(Err("gone".into()));
    let copy = crate::app::phone::Msg::Copy("Pixel 8".into(), pixel_route());
    drop(harness.state_mut().app.step(copy.into()));
    drop(harness.state_mut().app.step(failed.into()));
    harness.run();
    let said = harness.get_all_by_label("Could not copy from Pixel 8: gone").count();
    assert_eq!(said, 2, "in the Import tab and in the status line");
}

fn pixel_route() -> sin_library::devices::portable::Portable {
    sin_library::devices::portable::Portable::new(None, vec!["Pixel 8".into(), "DCIM".into()])
}

fn session() -> sin_cloud::oauth::Session {
    let tokens = sin_cloud::oauth::Tokens {
        access_token: "a".into(),
        refresh_token: None,
        expires_in: None,
    };
    sin_cloud::oauth::Session::new(sin_cloud::oauth::Client::default(), tokens)
}

#[test]
fn every_drive_stage_is_described() {
    let session = session();
    let (id, relative) = ("1".into(), "a.jpg".into());
    let remote =
        sin_cloud::drive::RemoteFile { id, relative, size: Some(10), md5: None, modified: None };
    let stages = [
        drive::Stage::SigningIn,
        drive::Stage::Listing,
        drive::Stage::Listed(vec![remote]),
        drive::Stage::Downloading { done: 1, total: 2, failed: 0 },
        drive::Stage::Done { saved: 1, already: 0, failed: vec![] },
        drive::Stage::Failed("quota".into()),
    ];
    for stage in stages {
        let mut harness = harness(signed_in_at(&session, stage));
        harness.get_by_label("Google Drive").click();
        harness.run();
        harness.get_by_label("Signed in as Ann");
    }
}

fn signed_in_at(session: &sin_cloud::oauth::Session, stage: drive::Stage) -> App {
    let mut app = App { tab: Tab::Import, ..App::default() };
    app.drive.account = Some("Ann".into());
    app.drive.session = Some(session.clone());
    app.drive.stage = stage;
    app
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
fn a_visit_without_a_library_offers_to_choose_one() {
    let mut app = App::default();
    drop(app.open_path("/elsewhere/b.jpg".into(), false));
    let mut harness = harness(app);
    harness.get_by_label("Choose your library…").click();
    harness.run_steps(2);
    let asked = harness.state().sent.iter().any(|command| {
        matches!(
            command,
            crate::app::Cmd::Merge(crate::model::Cmd::PickFolder(crate::model::Side::Library))
        )
    });
    assert!(asked, "the folder picker is asked for");
}

#[test]
fn a_newer_version_opens_its_page_and_the_name_holds_the_setting() {
    let mut app = App::default();
    let page = "https://github.com/a/b/releases/tag/v9.0.0".to_owned();
    app.updates.newer = Some(sin_cloud::releases::Release { version: "9.0.0".into(), page });
    let mut harness = harness(app);
    harness.get_by_label("Version 9.0.0 is out").click();
    harness.run();
    let opened = harness.state().sent.iter().any(|command| {
        matches!(command, crate::app::Cmd::Updates(crate::app::updates::Cmd::OpenPage(_)))
    });
    assert!(opened && harness.state().app.updates.newer.is_none());
    harness.get_by_label(crate::text::TITLE).click();
    harness.run();
    harness.get_by_label(&format!("Version {}", crate::app::updates::VERSION));
    harness.get_by_label("Tell me when a newer version is out").click();
    harness.run();
    assert!(!harness.state().app.updates.check);
}
