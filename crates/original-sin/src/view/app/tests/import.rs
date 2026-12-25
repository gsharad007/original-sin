//! Import: phones, cameras and Google Drive.

use super::*;

#[test]
fn import_offers_devices_and_google_drive() {
    let mut app = App { tab: Tab::Import, ..App::default() };
    let folder = sin_devices::Place::Folder("/media/cam/DCIM".into());
    app.devices = vec![sin_devices::Device { name: "Camera".into(), place: folder }];
    let mut harness = harness(app);
    harness.get_by_label("\u{1f4f7}  Camera").click();
    harness.run();
    assert_eq!(harness.state().app.merge.setup_snapshot().takeout, Some("/media/cam/DCIM".into()));
    harness.get_by_label("Google Drive").click();
    harness.run();
    harness.get_by_label("Sign in with Google\u{2026}");
}

#[test]
fn import_says_whether_devices_are_still_looked_for() {
    let app = App { tab: Tab::Import, looking: true, ..App::default() };
    let mut harness = harness(app);
    harness.get_by_label("Looking for phones and cameras\u{2026}");
    harness.state_mut().app.looking = false;
    harness.run();
    harness.get_by_label_contains("Plug in a phone");
}

#[test]
fn a_windows_phone_is_copied_from_and_says_how_it_went() {
    let mut app = App { tab: Tab::Import, ..App::default() };
    let place = sin_devices::Place::Portable(pixel_route());
    app.devices = vec![sin_devices::Device { name: "Pixel 8".into(), place }];
    let mut harness = harness(app);
    harness.get_by_label("\u{1f4f7}  Pixel 8").click();
    harness.run_steps(3);
    harness.get_by_label("Copying 0 of 0 from Pixel 8\u{2026}");
    let mut staged = sin_devices::portable::Staged { stopped: true, ..Default::default() };
    staged.failed.push("a.jpg: It is locked.".into());
    drop(harness.state_mut().app.step(crate::app::phone::Msg::Copied(Ok(staged)).into()));
    harness.run();
    harness.get_by_label_contains("a.jpg: It is locked.");
    let failed = crate::app::phone::Msg::Copied(Err("gone".into()));
    let copy = crate::app::phone::Msg::Copy("Pixel 8".into(), pixel_route());
    drop(harness.state_mut().app.step(copy.into()));
    drop(harness.state_mut().app.step(failed.into()));
    harness.run();
    let said = harness.get_all_by_label("Could not copy from Pixel 8: gone").count();
    assert_eq!(said, 2, "in the Import tab and in the status line");
}

fn pixel_route() -> sin_devices::portable::Portable {
    sin_devices::portable::Portable::new(None, vec!["Pixel 8".into(), "DCIM".into()])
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

/// One photo to import into an empty library, or, `alike`, two of a photo
/// that is already there.
fn compared(alike: bool) -> Harness<'static, State> {
    use merge::{Msg as Merge, ScanEnd, Side};
    use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};
    let facts = |path: &str, label: u8| {
        let hash = ContentHash::from_bytes([label; 32]);
        let local = LocalSecond::parse_exif("2024:03:15 10:20:30");
        Facts { local, ..Facts::bare(path.into(), MediaKind::Photo, hash) }
    };
    let library: Vec<Facts> = alike.then(|| facts("lib/a.jpg", 1)).into_iter().collect();
    let takeout = vec![facts("t/a.jpg", 2), facts("t/b.jpg", 3)];
    let judgements = sin_core::judge(&library, &takeout);
    let scan = sin_engine::Scan {
        library,
        takeout,
        judgements,
        unreadable: vec![],
        keepsakes: sin_core::Keepsakes::default(),
    };
    let mut app = App { tab: Tab::Import, ..App::default() };
    let picked = [(Side::Library, "/photos"), (Side::Takeout, "/takeout")];
    let picked = picked.map(|(side, path)| Merge::Picked(side, path.into()));
    let ended = Merge::ScanEnded(ScanEnd::Done(Box::new(scan)));
    for msg in picked.into_iter().chain([Merge::StartScan, ended]) {
        drop(app.step(msg.into()));
    }
    harness(app)
}

#[test]
fn enter_goes_through_an_import_and_a_copy_is_still_asked_about() {
    let mut harness = compared(false);
    let copies = |harness: &Harness<'static, State>| {
        asked_for(harness, |c| matches!(c, crate::app::Cmd::Merge(merge::Cmd::Absolve { .. })))
    };
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Yes, copy");
    assert!(!copies(&harness), "only asked");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert!(copies(&harness));
}

#[test]
fn everything_found_by_an_import_has_letters() {
    for alike in [false, true] {
        reach::all_lettered(&mut compared(alike), "in what was found");
    }
    let mut asking = compared(false);
    let ask = |harness: &mut Harness<'static, State>| reach::strike(harness, &[Key::Enter]);
    reach::lettered_over(&mut asking, ask, "when asked to copy");
}

#[test]
fn the_photos_in_doubt_are_settled_by_keys() {
    let mut harness = compared(true);
    let undecided = |harness: &Harness<'static, State>| match &harness.state().app.merge.screen {
        crate::model::Screen::Findings(findings) => Some(findings.tally.undecided),
        _ => None,
    };
    harness.get_by_label("for you to decide").click();
    harness.run_steps(3);
    assert_eq!(undecided(&harness), Some(2));
    harness.get_by_label("Keep my original (K)");
    harness.key_press(Key::K);
    harness.run_steps(3);
    assert_eq!(undecided(&harness), Some(1));
    harness.key_press(Key::I);
    harness.run_steps(3);
    assert_eq!(undecided(&harness), Some(0));
}
