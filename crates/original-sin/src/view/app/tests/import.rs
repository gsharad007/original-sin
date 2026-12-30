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
    let done = drive::Stage::Done { saved: 1, already: 0, failed: vec![], folder: "/t".into() };
    let stages = [
        (drive::Stage::SigningIn, "Finish signing in in your browser\u{2026}"),
        (drive::Stage::Listing, "Looking through the folder\u{2026}"),
        (drive::Stage::Listed(vec![remote]), "Found 1 photos and videos (10 B)."),
        (
            drive::Stage::Downloading { done: 1, total: 2, failed: 0 },
            "Downloading 1 of 2 (0 failed)",
        ),
        (done, "Downloaded 1, 0 were already here, 0 failed."),
        (drive::Stage::Failed("quota".into()), "quota"),
    ];
    for (stage, said) in stages {
        let mut harness = harness(signed_in_at(&session, stage));
        harness.get_by_label("Google Drive").click();
        harness.run();
        harness.get_by_label("Signed in as Ann");
        harness.get_by_label(said);
    }
}

#[test]
fn a_sign_in_under_way_can_be_cancelled() {
    let mut app = App { tab: Tab::Import, ..App::default() };
    app.drive.client.id = "client".into();
    drop(app.step(drive::Msg::SignIn.into()));
    let mut harness = harness(app);
    harness.get_by_label("Google Drive").click();
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    drop(harness.state_mut().app.step(drive::Msg::SignedIn(Err("cancelled".into())).into()));
    assert_eq!(harness.state().app.drive.stage, drive::Stage::Idle);
}

fn signed_in_at(session: &sin_cloud::oauth::Session, stage: drive::Stage) -> App {
    let mut app = App { tab: Tab::Import, ..App::default() };
    app.drive.account = Some("Ann".into());
    app.drive.session = Some(session.clone());
    app.drive.stage = stage;
    app
}

#[test]
fn files_that_did_not_come_over_are_named_on_the_pages_after() {
    let mut app = App { tab: Tab::Import, ..App::default() };
    drop(app.step(crate::app::phone::Msg::Copy("Pixel 8".into(), pixel_route()).into()));
    let picked = merge::Msg::Picked(merge::Side::Library, "/lib".into());
    drop(app.step(picked.into()));
    let failed = vec!["a.jpg: It is locked.".into(), "b.jpg: It is gone.".into()];
    let folder = "/stage".into();
    let staged = sin_devices::portable::Staged { folder, copied: 4, failed, ..Default::default() };
    drop(app.step(crate::app::phone::Msg::Copied(Ok(staged)).into()));
    let mut harness = harness(app);
    assert!(matches!(harness.state().app.merge.screen, merge::Screen::Scanning(_)));
    harness.get_by_label("2 files did not come over from Pixel 8.");
    harness.get_by_label("Which and why").click();
    harness.run_steps(3);
    harness.get_by_label("a.jpg: It is locked.");
    harness.get_by_label("b.jpg: It is gone.");
}

#[test]
fn what_an_import_goes_by_is_above_where_its_photos_are_picked() {
    let setup = merge::Setup { library: Some("/lib".into()), ..merge::Setup::new() };
    let merge = merge::Model::new(merge::Screen::Setup(setup));
    let harness = harness(App { tab: Tab::Import, merge, ..App::default() });
    let top = |label: &str| harness.get_by_label(label).rect().top();
    let choices = ["Into", "New photos go into folders named", "Read every file again"];
    let sources = ["Import from", "Choose zip\u{2026}", "Look again", "Google Drive"];
    for choice in choices {
        assert!(sources.iter().all(|source| top(choice) < top(source)), "{choice}");
    }
}
