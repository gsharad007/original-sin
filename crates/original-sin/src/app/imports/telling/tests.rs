use sin_core::{Action, ContentHash, Facts, MediaKind};
use sin_engine::Scan;

use super::*;
use crate::app::library::testing::library;
use crate::app::{Msg, merge};
use crate::model::ScanEnd;

/// The app once comparing an import with the library has ended so, while
/// the user looks at `tab`.
fn compared(tab: Tab, end: ScanEnd) -> App {
    let mut app = App { library: library(&["a.jpg"]), ..App::default() };
    drop(app.step(merge::Msg::Picked(merge::Side::Library, "/lib".into()).into()));
    drop(app.step(Msg::UseSource("/t".into())));
    app.tab = tab;
    app.library.notice = None;
    drop(app.step(merge::Msg::ScanEnded(end).into()));
    app
}

/// A scan of one photo in the library and these in the import, which are
/// the same photo saved again if `alike`.
fn scan(count: u8, alike: bool) -> Box<Scan> {
    let facts = |path: String, label: u8| {
        let local = sin_core::LocalSecond::parse_exif("2024:03:15 10:20:30");
        let content = ContentHash::from_bytes([label; 32]);
        Facts { local, ..Facts::bare(path.into(), MediaKind::Photo, content) }
    };
    let library: Vec<Facts> = alike.then(|| facts("a.jpg".into(), 255)).into_iter().collect();
    let takeout: Vec<Facts> = (0..count).map(|n| facts(format!("t/{n}.jpg"), n)).collect();
    let judgements = sin_core::judge(&library, &takeout);
    Box::new(Scan { library, takeout, judgements, ..Scan::default() })
}

#[test]
fn how_comparing_went_is_told_to_a_user_who_looks_elsewhere() {
    let told = |tab, end| compared(tab, end).library.notice;
    let new = told(Tab::Library, ScanEnd::Done(scan(2, false)));
    assert_eq!(new.as_deref(), Some("Found 2 photos new to the library. See Import."));
    let doubtful = told(Tab::Map, ScanEnd::Done(scan(3, true)));
    let said = "The import has nothing new. 3 for you to decide. See Import.";
    assert_eq!(doubtful.as_deref(), Some(said));
    let failed = told(Tab::Library, ScanEnd::Failed("it is gone".into()));
    let said = "Could not compare the import with the library: it is gone";
    assert_eq!(failed.as_deref(), Some(said));
    assert_eq!(told(Tab::Library, ScanEnd::Cancelled), None, "as was asked");
    assert_eq!(told(Tab::Import, ScanEnd::Done(scan(2, false))), None, "it is on screen");
}

#[test]
fn an_import_that_ends_early_says_how_many_are_missing_and_why() {
    let mut app = compared(Tab::Import, ScanEnd::Done(scan(3, false)));
    for msg in [merge::Msg::AskCommit, merge::Msg::Commit] {
        drop(app.step(msg.into()));
    }
    let Screen::Absolving(copying) = &app.merge.screen else { panic!("copying") };
    let Some(Action::Copy(job)) = copying.actions.first() else { panic!("a photo to copy") };
    let full = sin_engine::CopyError::Io(std::io::ErrorKind::StorageFull.into());
    let ended = sin_engine::Outcome { job: job.clone(), result: Err(full) };
    drop(app.step(merge::Msg::Absolved(vec![ended]).into()));
    let said = "Imported 0 files. 2 photos not copied because the disk is full. \
                1 could not be copied; see Import.";
    assert_eq!(app.library.notice.as_deref(), Some(said));
}

#[test]
fn what_did_not_come_over_is_known_only_for_the_import_it_is_missing_from() {
    let mut app = compared(Tab::Import, ScanEnd::Done(scan(1, false)));
    let done = |folder: &str, failed: &[&str]| drive::Stage::Done {
        saved: 1,
        already: 0,
        failed: failed.iter().map(ToString::to_string).collect(),
        folder: folder.into(),
    };
    app.drive.stage = done("/t", &["b.jpg: gone"]);
    assert_eq!(app.left_behind(), Some(("Google Drive", &["b.jpg: gone".to_owned()][..])));
    app.drive.stage = done("/other", &["b.jpg: gone"]);
    assert_eq!(app.left_behind(), None);
    app.drive.stage = done("/t", &[]);
    assert_eq!(app.left_behind(), None);
    app.phone.stage = copied("/t", &["c.jpg: locked"]);
    assert_eq!(app.left_behind(), Some(("Pixel", &["c.jpg: locked".to_owned()][..])));
    app.phone.stage = copied("/other", &["c.jpg: locked"]);
    assert_eq!(app.left_behind(), None);
}

/// What a phone comes to once copied from into this folder.
fn copied(folder: &str, failed: &[&str]) -> phone::Stage {
    let failed = failed.iter().map(ToString::to_string).collect();
    let folder = folder.into();
    let staged = sin_devices::portable::Staged { folder, failed, ..Default::default() };
    phone::Stage::Done { device: "Pixel".into(), staged }
}
