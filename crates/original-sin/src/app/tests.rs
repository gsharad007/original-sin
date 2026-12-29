use sin_core::Place;

use super::*;
use crate::app::library::Field;
use crate::app::library::testing::library;
use crate::app::tasks::Kind;
use crate::model::Side;
use crate::model::{Screen, Setup};

fn with_library(root: &str) -> App {
    let setup = Setup { library: Some(root.into()), ..Setup::new() };
    App::new(merge::Model::new(Screen::Setup(setup)))
}

#[test]
fn the_library_tab_opens_the_chosen_library_once() {
    let mut app = with_library("/photos");
    let commands = app.step(Msg::Tab(Tab::Library));
    assert!(
        matches!(&commands[..], [Cmd::Library(library::Cmd::Open { root, .. })] if root.ends_with("photos"))
    );
    assert!(app.step(Msg::Tab(Tab::Map)).is_empty());
    assert_eq!(app.tab, Tab::Map);
    assert!(App::default().step(Msg::Tab(Tab::Library)).is_empty());
}

#[test]
fn the_library_chosen_last_time_opens_as_the_window_does() {
    let mut app = with_library("/photos");
    let ask = Cmd::Updates(updates::Cmd::Ask);
    let started = app.start();
    assert!(matches!(&started[..], [Cmd::Library(library::Cmd::Open { .. }), Cmd::Updates(_)]));
    assert!(matches!(&App::default().start()[..], [Cmd::Updates(_)]), "nothing chosen yet");
    assert!(matches!(ask, Cmd::Updates(updates::Cmd::Ask)));
}

#[test]
fn the_import_tab_looks_for_devices() {
    let mut app = App::default();
    assert!(matches!(&app.step(Msg::Tab(Tab::Import))[..], [Cmd::DetectDevices]));
    assert!(matches!(&app.step(Msg::DetectDevices)[..], [Cmd::DetectDevices]) && app.looking);
    assert!(app.step(Msg::Devices(Vec::new())).is_empty() && !app.looking);
    let place = sin_devices::Place::Folder("/media/cam/DCIM".into());
    let device = Device { name: "Camera".into(), place };
    drop(app.step(Msg::Devices(vec![device.clone()])));
    assert_eq!(app.devices, [device]);
}

#[test]
fn a_chosen_source_becomes_the_import_folder() {
    let mut app = App::default();
    drop(app.step(Msg::UseSource("/media/cam/DCIM".into())));
    assert_eq!(app.tab, Tab::Import);
    assert_eq!(app.merge.setup_snapshot().takeout, Some("/media/cam/DCIM".into()));
}

#[test]
fn choosing_a_source_starts_comparing_it_with_the_library() {
    let mut app = with_library("/lib");
    let commands = app.step(Msg::UseSource("/media/cam/DCIM".into()));
    assert!(matches!(&commands[..], [Cmd::Merge(merge::Cmd::Scan(_))]), "{commands:?}");
    assert!(matches!(app.merge.screen, merge::Screen::Scanning(_)));
}

#[test]
fn the_new_photos_are_shown_alone_after_an_import() {
    let mut app = with_library("/lib");
    app.library = library(&["a.jpg"]);
    absolving(&mut app, "/t");
    drop(app.step(Msg::Merge(merge::Msg::Absolved(vec![]))));
    app.tab = Tab::Import;
    drop(app.step(Msg::Merge(merge::Msg::ShowNew)));
    assert_eq!(app.tab, Tab::Library);
    assert_eq!(app.library.collection, sin_catalog::Collection::Paths(Vec::new()));
}

#[test]
fn a_finished_import_reloads_the_open_library() {
    let mut app = with_library("/lib");
    app.library = library(&["a.jpg"]);
    absolving(&mut app, "/t");
    app.track_imports();
    assert!(app.library.tasks.is_running(Kind::Import), "shown in the status line");
    assert!(matches!(&app.step(tasks::Msg::Stop(Kind::Import).into())[..], [Cmd::Merge(_)]));
    let commands = app.step(Msg::Merge(merge::Msg::Absolved(vec![])));
    assert!(commands.iter().any(|c| matches!(c, Cmd::Library(library::Cmd::Open { .. }))));
    assert!(!app.library.tasks.is_running(Kind::Import));
    assert_eq!(app.library.notice.as_deref(), Some("Imported 0 files."));
}

#[test]
fn what_an_import_brought_is_kept_before_the_library_is_read_again() {
    let mut app = with_library("/lib");
    app.library = library(&["a.jpg"]);
    absolving(&mut app, "/t");
    app.track_imports();
    if let Screen::Absolving(absolving) = &mut app.merge.screen {
        absolving.request.library = "/lib".into();
        let extras = sin_core::Extras { favorite: true, ..Default::default() };
        absolving.gains = [("a.jpg".into(), extras)].into();
    }
    let commands = app.step(Msg::Merge(merge::Msg::Absolved(vec![])));
    let place = |wanted: fn(&library::Cmd) -> bool| {
        commands.iter().position(|c| matches!(c, Cmd::Library(command) if wanted(command)))
    };
    let kept = place(|c| matches!(c, library::Cmd::KeepGains { .. })).expect("kept");
    assert!(place(|c| matches!(c, library::Cmd::Open { .. })).is_some_and(|read| kept < read));
    assert!(app.library.catalog.entries()[0].meta.favorite);
    let told = "Imported 0 files. Added 1 favourite.";
    assert_eq!(app.library.notice.as_deref(), Some(told));
}

#[test]
fn the_map_fits_shows_and_places_photos() {
    let mut app = App { library: library(&["a.jpg", "b.jpg"]), ..App::default() };
    let place = Place::try_new(48.85, 2.35, None).expect("place");
    app.library
        .catalog
        .replace_meta(0, sin_catalog::Meta { place: Some(place), ..Default::default() });
    drop(app.step(map::Msg::Fit((800.0, 600.0)).into()));
    assert!(app.map.fitted && app.map.view.zoom > map::WORLD.zoom);
    drop(app.step(map::Msg::Show(vec![0]).into()));
    assert_eq!((app.tab, app.library.shown.clone()), (Tab::Library, vec![0]));
    app.library.selected = [0].into();
    let commands = app.step(map::Msg::PlaceChosen(10.0, 20.0).into());
    assert!(matches!(&commands[..], [Cmd::Library(library::Cmd::Write { .. })]));
    assert!(app.step(map::Msg::Pan(1.0, 1.0).into()).is_empty());
}

#[test]
fn a_finished_drive_download_becomes_the_import_source() {
    let mut app = App::default();
    let tokens = sin_cloud::oauth::Tokens {
        access_token: "a".into(),
        refresh_token: None,
        expires_in: None,
    };
    let session = sin_cloud::oauth::Session::new(sin_cloud::oauth::Client::default(), tokens);
    app.drive.stage = drive::Stage::Downloading { done: 1, total: 3, failed: 0 };
    app.track_imports();
    assert!(matches!(&app.step(tasks::Msg::Stop(Kind::Drive).into())[..], [Cmd::Drive(_)]));
    let shown = app.library.tasks.get(Kind::Drive).map(|t| (t.done, t.total, t.stopping));
    assert_eq!(shown, Some((1, 3, true)));
    let done = drive::Msg::Downloaded(Ok((session, vec![], "/stage".into())));
    drop(app.step(done.into()));
    let told = "Downloaded 0 files from Google Drive.";
    assert_eq!((app.library.tasks.is_empty(), app.library.notice.as_deref()), (true, Some(told)));
    assert_eq!(app.merge.setup_snapshot().takeout, Some("/stage".into()));
    assert!(matches!(&app.step(drive::Msg::Link("x".into()).into())[..], []));
}

#[test]
fn a_download_that_ends_during_an_import_says_where_it_is_and_a_finished_one_gives_way() {
    let mut app = App::default();
    absolving(&mut app, "/first");
    drop(app.step(Msg::UseSource("/second".into())));
    assert_eq!(app.library.notice.as_deref(), Some("Once this import is over, import /second."));
    assert_eq!(
        (app.merge.setup_snapshot().takeout, app.tab),
        (Some("/first".into()), Tab::Library)
    );
    drop(imported(&mut app, "/first", vec![]));
    drop(app.step(Msg::UseSource("/second".into())));
    assert_eq!(
        (app.merge.setup_snapshot().takeout, app.tab),
        (Some("/second".into()), Tab::Import)
    );
}

#[test]
fn a_drive_download_that_fails_says_why_wherever_one_looks() {
    let mut app = App::default();
    app.drive.stage = drive::Stage::Downloading { done: 1, total: 3, failed: 0 };
    app.track_imports();
    drop(app.step(drive::Msg::Downloaded(Err("the disk is full".into())).into()));
    let told = "Could not download from Google Drive: the disk is full";
    assert_eq!((app.library.tasks.is_empty(), app.library.notice.as_deref()), (true, Some(told)));
}

#[test]
fn a_photo_in_the_library_opens_in_its_viewer() {
    let mut app = with_library("/lib");
    app.library = library(&["a.jpg", "b.jpg"]);
    let commands = app.step(Msg::OpenPath("/lib/b.jpg".into(), false));
    assert!(commands.is_empty(), "the library is open already");
    assert_eq!((app.tab, app.visiting.clone()), (Tab::Library, None));
    assert_eq!(app.library.viewer.as_ref().map(|v| v.at), Some(1));
    assert!(app.opening.is_none());
}

#[test]
fn a_photo_in_an_added_folder_opens_in_the_library() {
    let disk = |path: &str| Msg::OpenPath(path.into(), false);
    let mut app = with_library("/lib");
    app.library = library(&["a.jpg", "/disk/2019/b.jpg"]);
    app.library.folders = vec![("/disk".into(), true)];
    assert!(app.step(disk("/disk/2019/b.jpg")).is_empty(), "the library is open already");
    let b = app.library.catalog.find(Path::new("/disk/2019/b.jpg"));
    assert_eq!((app.visiting.clone(), app.library.viewer.as_ref().map(|v| v.at)), (None, b));
    drop(app.step(disk("/elsewhere/c.jpg")));
    let back = app.step(disk("/disk/2019/b.jpg"));
    assert!(
        matches!(&back[..], [.., Cmd::Library(library::Cmd::Open { root, .. })] if root.ends_with("lib")),
        "known while looking elsewhere: {back:?}"
    );
    assert_eq!(app.visiting, None);
}

#[test]
fn a_photo_elsewhere_is_looked_at_without_becoming_the_library() {
    let mut app = with_library("/lib");
    let commands = app.step(Msg::OpenPath("/elsewhere/b.jpg".into(), false));
    assert!(
        matches!(&commands[..], [Cmd::Library(library::Cmd::Open { root, .. })] if root.ends_with("elsewhere"))
    );
    app.library = library(&["a.jpg", "b.jpg"]);
    app.library.root = Some("/elsewhere".into());
    drop(app.step(library::load::Msg::Card("A card".into()).into()));
    assert_eq!(app.library.viewer.as_ref().map(|v| v.at), Some(1), "shown once read");
    assert!(app.step(Msg::Tab(Tab::Map)).is_empty(), "the folder stays open");
    let saved = crate::settings::app_pairs(&app);
    assert!(saved.iter().any(|(key, value)| *key == "library" && value.ends_with("lib")));
    let back = app.step(Msg::LeaveVisit);
    assert!(
        matches!(&back[..], [Cmd::Library(library::Cmd::Open { root, .. })] if root.ends_with("lib"))
    );
    assert!(app.visiting.is_none());
}

#[test]
fn a_folder_is_looked_at_until_a_library_is_chosen() {
    let mut app = App::default();
    drop(app.step(Msg::OpenPath("/pictures".into(), true)));
    assert_eq!((app.visiting.clone(), app.opening.clone()), (Some("/pictures".into()), None));
    drop(app.step(Msg::Merge(merge::Msg::Picked(Side::Library, "/lib".into()))));
    assert!(app.visiting.is_none());
    assert!(App::default().step(Msg::OpenPath("/".into(), false)).is_empty(), "no folder");
}

fn pixel() -> sin_devices::portable::Portable {
    sin_devices::portable::Portable::new(None, vec!["Pixel 8".into(), "DCIM".into()])
}

/// The app copying an import from `takeout` into `/lib`.
fn absolving(app: &mut App, takeout: &str) {
    let request = crate::model::ScanRequest::new("/lib".into(), takeout.into());
    app.merge = merge::Model::new(Screen::Absolving(crate::model::Absolving::new(request, vec![])));
}

/// An import from `takeout` that has just finished, cleanly or not.
fn imported(app: &mut App, takeout: &str, outcomes: Vec<sin_engine::Outcome>) -> Vec<Cmd> {
    absolving(app, takeout);
    app.step(Msg::Merge(merge::Msg::Absolved(outcomes)))
}

/// Four photos copied from the phone into `/stage`.
fn staged(app: &mut App) {
    let staged =
        sin_devices::portable::Staged { folder: "/stage".into(), copied: 4, ..Default::default() };
    drop(app.step(phone::Msg::Copied(Ok(staged)).into()));
}

#[test]
fn a_phone_is_copied_from_then_imported_and_its_copies_dropped() {
    let mut app = App::default();
    let copy = app.step(phone::Msg::Copy("Pixel 8".into(), pixel()).into());
    assert!(matches!(&copy[..], [Cmd::Phone(phone::Cmd::Copy(_))]));
    drop(app.step(phone::Msg::Progress(1, 4).into()));
    let shown = app.library.tasks.get(Kind::Phone).map(|t| (t.done, t.total));
    assert_eq!(shown, Some((1, 4)), "shown in the status line");
    let stop = app.step(tasks::Msg::Stop(Kind::Phone).into());
    assert!(matches!(&stop[..], [Cmd::Phone(phone::Cmd::Cancel)]));
    staged(&mut app);
    assert_eq!(app.library.notice.as_deref(), Some("Copied 4 files from Pixel 8."));
    assert_eq!(app.merge.setup_snapshot().takeout, Some("/stage".into()));
    let done = imported(&mut app, "/stage", vec![]);
    assert!(
        done.iter().any(|c| matches!(c, Cmd::Phone(phone::Cmd::Forget(f)) if f.ends_with("stage")))
    );
}

#[test]
fn what_phones_sent_is_imported_and_its_copies_dropped() {
    let mut app = App::default();
    drop(app.step(home::Msg::Gathered(Ok("/sent/1".into())).into()));
    assert_eq!(app.merge.setup_snapshot().takeout, Some("/sent/1".into()));
    let done = imported(&mut app, "/sent/1", vec![]);
    let forgets = |c: &Cmd| matches!(c, Cmd::Phone(phone::Cmd::Forget(f)) if f.ends_with("1"));
    assert!(done.iter().any(forgets));
    drop(app.step(home::Msg::Gathered(Ok("/sent/2".into())).into()));
    let next = matches!(app.merge.screen, Screen::Scanning(_));
    assert!(next, "a finished import gives way to the next");
    assert_eq!(app.merge.setup_snapshot().takeout, Some("/sent/2".into()));
}

#[test]
fn an_import_under_way_is_not_swapped_for_what_phones_sent() {
    let mut app = App::default();
    drop(app.step(home::Msg::Waiting(2).into()));
    absolving(&mut app, "/first");
    app.home.asking = true;
    let commands = app.step(home::Msg::Import.into());
    assert!(!commands.iter().any(|command| matches!(command, Cmd::Home(_))));
    assert_eq!(app.library.notice.as_deref(), Some("Finish or cancel this import first."));
    assert!(!app.home.asking && app.tab == Tab::Import);
    assert_eq!(app.merge.setup_snapshot().takeout, Some("/first".into()));
}

/// Whether the phone's copies are dropped once an import ends that left
/// these actions, and this many files unread.
fn dropped_after(actions: Vec<sin_core::Action>, unread: usize) -> bool {
    let mut app = App::default();
    drop(app.step(phone::Msg::Copy("Pixel 8".into(), pixel()).into()));
    staged(&mut app);
    absolving(&mut app, "/stage");
    if let Screen::Absolving(absolving) = &mut app.merge.screen {
        (absolving.actions, absolving.unread) = (actions, unread);
    }
    let done = app.step(Msg::Merge(merge::Msg::Absolved(vec![])));
    done.iter().any(|c| matches!(c, Cmd::Phone(phone::Cmd::Forget(_))))
}

#[test]
fn a_phones_copies_stay_while_one_waits_for_a_choice_or_could_not_be_read() {
    let owned =
        sin_core::Action::Skip { path: "a.jpg".into(), why: sin_core::SkipReason::KeptOriginal };
    let waiting = sin_core::Action::Decide {
        path: "b.jpg".into(),
        doubt: sin_core::Doubt::Burst,
        candidates: Vec::new(),
    };
    assert!(dropped_after(vec![owned.clone()], 0));
    assert!(!dropped_after(vec![owned.clone(), waiting], 0));
    assert!(!dropped_after(vec![owned], 1));
}

#[test]
fn the_status_line_stops_counts_and_dismisses() {
    let mut app = App { library: library(&["a.jpg"]), ..App::default() };
    app.library.tasks.start(Kind::Export, 2);
    let stop = |app: &mut App, kind| app.step(tasks::Msg::Stop(kind).into());
    let export = stop(&mut app, Kind::Export);
    assert!(matches!(&export[..], [Cmd::Library(library::Cmd::Stop(Kind::Export))]));
    assert!(app.library.tasks.get(Kind::Export).is_some_and(|task| task.stopping));
    app.library.tasks.start(Kind::Save, 2);
    assert!(stop(&mut app, Kind::Save).is_empty(), "saving always finishes");
    drop(app.step(tasks::Msg::Progress(Kind::Thumbnails, 1, 4).into()));
    assert!(app.library.tasks.is_running(Kind::Thumbnails));
    app.library.notice = Some("x".into());
    drop(app.step(tasks::Msg::Dismiss.into()));
    assert!(app.library.notice.is_none());
}

#[test]
fn library_messages_reach_the_library() {
    let mut app = App { library: library(&["a.jpg"]), ..App::default() };
    drop(app.step(library::browse::Msg::SelectAll.into()));
    drop(app.step(library::viewer::Msg::Open(0).into()));
    drop(app.step(library::tools::Msg::Run(library::tools::Tool::OpenFile).into()));
    drop(app.step(library::load::Msg::Reload.into()));
    drop(app.step(library::edit::Msg::Draft(library::Field::Tag, "x".into()).into()));
    assert_eq!(app.library.draft(Field::Tag), "x");
    assert!(matches!(
        app.step(merge::Msg::BrowseZip.into())[..],
        [Cmd::Merge(merge::Cmd::PickZip)]
    ));
}

#[test]
fn an_upload_takes_the_drive_sign_in_or_says_to_set_it_up() {
    let mut app = App { library: library(&["a.jpg"]), ..App::default() };
    let run = library::tools::Msg::Run(library::tools::Tool::Upload);
    assert!(app.step(run.into()).is_empty());
    assert_eq!(app.library.notice.as_deref(), Some(text::DRIVE_FIRST));
    assert!(!app.library.tasks.is_running(Kind::Upload));
    app.drive.client.id = "client".into();
    let commands = app.step(library::tools::Msg::Run(library::tools::Tool::Upload).into());
    let [Cmd::Library(library::Cmd::Upload(uploading))] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(
        (uploading.signing.client.id.as_str(), uploading.signing.session.is_none()),
        ("client", true)
    );
    assert!(app.library.tasks.is_running(Kind::Upload));
}

#[test]
fn choosing_a_library_from_the_library_tab_opens_it() {
    let mut app = App::default();
    let commands = app.step(merge::Msg::Picked(Side::Library, "/pics".into()).into());
    let looks = |command: &Cmd| matches!(command, Cmd::Merge(merge::Cmd::LookAt(_)));
    assert!(
        matches!(&commands[..], [look, Cmd::Library(library::Cmd::Open { .. })] if looks(look))
    );
    app.tab = Tab::Import;
    let commands = app.step(merge::Msg::Picked(Side::Library, "/other".into()).into());
    assert!(matches!(&commands[..], [look] if looks(look)), "only looked at");
    let commands = app.step(Msg::Tab(Tab::Import));
    assert!(commands.iter().any(looks), "looked at again, as its folders may have changed");
}

#[test]
fn a_zip_chosen_on_an_earlier_day_is_looked_for_with_its_others() {
    let counts = |takeout: &str| {
        let mut app = App::default();
        let setup = Setup { takeout: Some(takeout.into()), ..Setup::default() };
        app.merge.screen = Screen::Setup(setup);
        let is_count = |command: &Cmd| matches!(command, Cmd::Merge(merge::Cmd::CountParts(zip)) if zip == Path::new(takeout));
        app.step(Msg::Tab(Tab::Import)).iter().filter(|command| is_count(command)).count()
    };
    assert_eq!((counts("/exports/a-001.zip"), counts("/exports")), (1, 0));
}

#[test]
fn updating_shared_albums_takes_the_drive_sign_in_or_says_to_set_it_up() {
    let mut app = App { library: library(&["a.jpg"]), ..App::default() };
    app.library.catalog.albums.add("Trip", [std::path::Path::new("a.jpg")]);
    let people = std::collections::BTreeSet::from(["ann@example.com".to_owned()]);
    app.library.shares.set("Trip", sin_catalog::shares::Share::new(people, false));
    let update = || library::family::Msg::Update.into();
    assert!(app.step(update()).is_empty());
    assert_eq!(app.library.notice.as_deref(), Some(text::DRIVE_FIRST));
    assert!(!app.library.tasks.is_running(Kind::Family));
    app.drive.client.id = "client".into();
    let commands = app.step(update());
    let [Cmd::Library(library::Cmd::Family(updating))] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(updating.signing.client.id, "client");
    assert!(app.library.tasks.is_running(Kind::Family));
}

#[test]
fn what_an_import_brought_is_backed_up_at_once_if_the_user_wants_that() {
    use crate::app::library::backup::Place;
    let outcome = || sin_engine::Outcome {
        job: sin_core::CopyJob {
            from: "a.jpg".into(),
            to: "2024/a.jpg".into(),
            content: sin_core::ContentHash::from_bytes([1; 32]),
            bytes: 1,
            stamp: None,
            taken: None,
            clock: None,
            place: None,
            caption: None,
        },
        result: Ok(sin_engine::Copied { details_kept: false }),
    };
    let backs_up = |app: &mut App, outcomes| {
        let done = imported(app, "/takeout", outcomes);
        done.iter().any(|c| matches!(c, Cmd::Library(library::Cmd::Backup { .. })))
    };
    let mut app = App { library: library::testing::library(&["b.jpg"]), ..App::default() };
    app.library.backups.add("/lib".into(), Place { folder: "/disk".into(), last: None });
    assert!(!backs_up(&mut app, vec![outcome()]), "not asked for");
    app.library.backups.after_import = true;
    assert!(!backs_up(&mut app, vec![]), "nothing came in");
    assert!(backs_up(&mut app, vec![outcome()]));
    app.library.tasks.finish(Kind::Backup);
    app.library.root = None;
    assert!(backs_up(&mut app, vec![outcome()]), "though the library is not open");
}
