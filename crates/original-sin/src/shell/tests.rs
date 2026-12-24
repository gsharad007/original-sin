use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::Mutex;
use std::time::Duration;

use eframe::Storage as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_cloud::http::{Failure, Request};
use sin_cloud::oauth::{Client, Session, Tokens};
use sin_video::slideshow::SlideshowOptions;

use super::*;
use crate::app::library::Msg::Tool;
use crate::app::library::tools::Msg::{Finished, Picasa};
use crate::app::{Tab, library};
use crate::model::{self as merge, Side};

mod family;
mod hidden;
mod saving;

/// A network that answers every request with the same bytes, or fails.
pub(crate) struct Canned(pub(crate) Result<Vec<u8>, Failure>, pub(crate) Mutex<Vec<String>>);

impl Canned {
    pub(crate) fn new(answer: Result<Vec<u8>, Failure>) -> Arc<Self> {
        Arc::new(Self(answer, Mutex::new(Vec::new())))
    }
}

impl Transport for Canned {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.1.lock().expect("lock").push(request.url.clone());
        self.0.clone()
    }
}

use sin_cloud::http::Transport;

struct Memory(BTreeMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

pub(crate) fn post() -> (Post, Receiver<Msg>) {
    let (outbox, inbox) = channel();
    (Post { outbox, ctx: egui::Context::default() }, inbox)
}

/// The first message `pick` takes. Each wait is generous, as tests run
/// together, and under coverage, can be slow; it ends as soon as one comes.
pub(crate) fn wait_for<T>(inbox: &Receiver<Msg>, pick: impl Fn(Msg) -> Option<T>) -> T {
    std::iter::from_fn(|| inbox.recv_timeout(Duration::from_secs(90)).ok())
        .find_map(pick)
        .expect("message")
}

pub(crate) use crate::app::library::Msg as Library;

/// A session signed in with a token that does not run out.
pub(crate) fn session() -> Session {
    let tokens = Tokens { access_token: "a".into(), refresh_token: None, expires_in: None };
    Session::new(Client::default(), tokens)
}

/// What the shell tells the app.
pub(crate) type Inbox = Receiver<Msg>;

/// The first library message `pick` takes.
pub(crate) fn hear<T>(inbox: &Inbox, pick: impl Fn(library::Msg) -> Option<T>) -> T {
    wait_for(inbox, |msg| match msg {
        Msg::Library(msg) => pick(msg),
        _ => None,
    })
}

fn shell() -> Shell {
    Shell::with_app(App::default(), &egui::Context::default())
}

#[test]
fn the_window_draws_every_tab_and_takes_background_messages() {
    // WHY: work started as the window opens answers in whichever frame it finishes
    let builder = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_max_steps(32);
    let mut harness = builder.build_eframe(|cc| Shell::new(cc, None));
    // WHY: "Choose another folder" where the computer has a folder for pictures to offer first
    harness.get_by_label_contains("folder\u{2026}");
    harness.get_by_label("Import").click();
    harness.run();
    harness.get_by_label("Import from");
    harness.get_by_label("Map").click();
    harness.run();
    let outbox = harness.state().outbox.clone();
    outbox.send(merge::Msg::Picked(Side::Library, "/photos".into()).into()).expect("sent");
    // WHY: running to rest would wait on background work that depends on the machine
    harness.step();
    assert_eq!(harness.state().app.library_root(), Some("/photos".into()));
}

#[test]
fn settings_are_saved_for_the_next_launch() {
    let mut shell = shell();
    drop(shell.app.step(merge::Msg::Picked(Side::Library, "/photos".into()).into()));
    shell.app.drive.client.id = "client".into();
    let mut storage = Memory(BTreeMap::new());
    eframe::App::save(&mut shell, &mut storage);
    assert_eq!(storage.get_string("library").as_deref(), Some("/photos"));
    assert_eq!(storage.get_string("drive-client-id").as_deref(), Some("client"));
}

#[test]
fn edits_are_written_beside_the_photo_and_saved_is_reported() {
    let folder = tempfile::tempdir().expect("temp");
    std::fs::write(folder.path().join("a.jpg"), b"jpeg").expect("photo");
    let mut shell = shell();
    let ctx = egui::Context::default();
    let meta = sin_catalog::Meta { favorite: true, ..Default::default() };
    shell.run(
        Cmd::Library(library::Cmd::Write {
            root: folder.path().into(),
            items: vec![("a.jpg".into(), 0, meta.clone()), ("a.jpg".into(), 1, meta)],
        }),
        &ctx,
    );
    assert_eq!(saved_result(&shell), Ok(2));
    assert!(sin_library::read_meta(folder.path(), "a.jpg".as_ref()).favorite);
    assert!(sin_library::read_meta_of(folder.path(), "a.jpg".as_ref(), 1).favorite);
    let albums = sin_catalog::Albums::default();
    shell.run(Cmd::Library(library::Cmd::SaveAlbums { root: folder.path().into(), albums }), &ctx);
    assert_eq!(saved_result(&shell), Ok(0));
}

fn saved_result(shell: &Shell) -> Result<usize, String> {
    wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(library::Msg::Edit(library::edit::Msg::Saved(result))) => Some(result),
        _ => None,
    })
}

#[test]
fn cancelling_reaches_the_running_work() {
    let mut shell = shell();
    let ctx = egui::Context::default();
    let export = Cancel::default();
    shell.stops.insert(Kind::Export, export.clone());
    shell.run(Cmd::Library(library::Cmd::Stop(Kind::Export)), &ctx);
    assert!(export.is_requested());
    shell.run(Cmd::Library(library::Cmd::Stop(Kind::Faces)), &ctx);
    shell.run(Cmd::Library(library::Cmd::Stop(Kind::Thumbnails)), &ctx);
    let stopped = wait_for(&shell.inbox, |msg| match msg {
        Msg::Tasks(tasks::Msg::Progress(kind, done, total)) => Some((kind, done, total)),
        _ => None,
    });
    assert_eq!(stopped, (Kind::Thumbnails, 0, 0), "the status line hears it stopped");
    shell.run(Cmd::Merge(merge::Cmd::Cancel), &ctx);
    assert!(shell.merge_cancel.is_requested());
    shell.run(Cmd::Drive(crate::app::drive::Cmd::Cancel), &ctx);
    assert!(shell.drive_stop.load(Ordering::Relaxed));
    let none = library::Cmd::MakeThumbnails(library::Making {
        root: "/lib".into(),
        photos: Vec::new(),
        limit: 0,
        large: false,
    });
    shell.run(Cmd::Library(none), &ctx);
    assert_eq!(shell.loader.ahead(), None);
}

#[test]
fn devices_are_looked_for_in_the_background() {
    let mut shell = shell();
    shell.run(Cmd::DetectDevices, &egui::Context::default());
    let found =
        wait_for(
            &shell.inbox,
            |msg| if let Msg::Devices(found) = msg { Some(found) } else { None },
        );
    assert!(found.iter().all(|device| device.shown().ends_with("DCIM")));
}

#[test]
fn opening_a_library_lists_its_photos() {
    let folder = tempfile::tempdir().expect("temp");
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([9, 9, 9]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("png");
    std::fs::File::create(folder.path().join("a.png"))
        .and_then(|mut f| f.write_all(bytes.get_ref()))
        .expect("photo");
    let mut shell = shell();
    let ctx = egui::Context::default();
    for command in shell.app.step(merge::Msg::Picked(Side::Library, folder.path().into()).into()) {
        shell.run(command, &ctx);
    }
    assert!(shell.app.step(Msg::Tab(Tab::Library)).is_empty());
    let done = wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(library::Msg::Load(library::load::Msg::Done(_, found))) => Some(found),
        _ => None,
    });
    let found = (*done).expect("opened");
    assert_eq!(found.opened.catalog.len(), 1);
}

#[test]
fn an_export_runs_in_the_background_and_says_what_it_saved() {
    let folder = tempfile::tempdir().expect("temp");
    let out = folder.path().join("out");
    let mut shell = shell();
    let options = sin_output::export::ExportOptions {
        folder: out.clone(),
        longest_side: None,
        format: sin_output::export::Format::Png,
        watermark: None,
    };
    let export = library::Cmd::Export { root: folder.path().into(), items: Vec::new(), options };
    shell.run(Cmd::Library(export), &egui::Context::default());
    let heard = wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(Tool(Finished(kind, said))) => Some((kind, said)),
        _ => None,
    });
    assert_eq!(heard, (Kind::Export, format!("Exported 0 of 0 to {}.", out.display())));
    assert!(shell.stops.contains_key(&Kind::Export), "it can be stopped");
}

#[test]
fn sheets_and_picasa_albums_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    let sheet = library::Cmd::Sheet { root: root.clone(), items: Vec::new(), folder: root.clone() };
    ran(&mut shell, sheet, |m| matches!(m, Tool(Finished(Kind::Sheet, _))));
    ran(&mut shell, library::Cmd::ReadPicasa { root }, |m| matches!(m, Tool(Picasa(_))));
    assert!(shell.stops.contains_key(&Kind::Sheet) && shell.stops.contains_key(&Kind::Picasa));
}

#[test]
fn pages_collages_and_place_names_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    shell.web = Canned::new(Err(Failure::Network("offline".into())));
    let to = library::print::Destination::Folder(root.join("pages"));
    let options = sin_output::print::PrintOptions::default();
    let pages = library::print::Pages { root: root.clone(), items: Vec::new(), options, to };
    ran(&mut shell, library::Cmd::Print(pages), |m| matches!(m, library::Msg::Print(_)));
    let options = sin_stitch::collage::CollageOptions::default();
    let making = library::collage::Making { root, items: Vec::new(), options };
    let making = library::Cmd::Collage(making);
    ran(&mut shell, making, |m| {
        matches!(m, library::Msg::Collage(library::collage::Msg::Made(..)))
    });
    ran(&mut shell, library::Cmd::Places, |m| matches!(m, Tool(library::tools::Msg::Places(_))));
    let kinds = [Kind::Print, Kind::Collage, Kind::Places];
    assert!(kinds.iter().all(|k| shell.stops.contains_key(k)));
}

#[test]
fn merges_and_panoramas_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    let merging = library::merge::Merging { root: root.clone(), items: Vec::new() };
    let merged =
        |m: &library::Msg| matches!(m, library::Msg::Merge(library::merge::Msg::Merged(..)));
    ran(&mut shell, library::Cmd::Merge(merging), merged);
    let stitching = library::stitch::Stitching { root, items: Vec::new() };
    let stitched =
        |m: &library::Msg| matches!(m, library::Msg::Stitch(library::stitch::Msg::Stitched(..)));
    ran(&mut shell, library::Cmd::Stitch(stitching), stitched);
    assert!([Kind::Merge, Kind::Stitch].iter().all(|k| shell.stops.contains_key(k)));
}

#[test]
fn slideshows_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    let showing = library::slideshow::Showing {
        root,
        items: Vec::new(),
        options: SlideshowOptions::default(),
    };
    let shown = |m: &library::Msg| {
        matches!(m, library::Msg::Slideshow(library::slideshow::Msg::Made(Err(_))))
    };
    ran(&mut shell, library::Cmd::Slideshow(showing), shown);
    assert!(shell.stops.contains_key(&Kind::Slideshow));
}

#[test]
fn scans_are_split_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let splitting = library::prints::Splitting { root: folder.path().into(), items: Vec::new() };
    let split = |m: &library::Msg| matches!(m, library::Msg::Prints(library::prints::Msg::Split(split)) if split.scans.is_empty());
    ran(&mut shell(), library::Cmd::Split(splitting), split);
}

#[test]
fn growing_up_videos_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let making = library::growing::Making {
        root: folder.path().to_path_buf(),
        person: "Ana".into(),
        photos: Vec::new(),
        options: sin_video::grow::GrowOptions::default(),
        music: None,
    };
    let made =
        |m: &library::Msg| matches!(m, library::Msg::Growing(library::growing::Msg::Made(Err(_))));
    ran(&mut shell(), library::Cmd::Grow(Box::new(making)), made);
}

#[test]
fn a_backup_runs_in_the_background_and_reports_what_it_copied() {
    let folder = tempfile::tempdir().expect("temp");
    let (root, to) = (folder.path().join("photos"), folder.path().join("backup"));
    for made in [&root, &to] {
        std::fs::create_dir_all(made).expect("mkdir");
    }
    std::fs::write(root.join("a.jpg"), b"photo").expect("write");
    let mut shell = shell();
    let backup = library::Cmd::Backup { root: root.clone(), to: to.clone(), deep: false };
    shell.run(Cmd::Library(backup), &egui::Context::default());
    let report = wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(library::Msg::Backup(library::backup::Msg::Done(report))) => Some(report),
        _ => None,
    });
    assert_eq!((report.library, report.folder), (root, to.clone()));
    assert_eq!(report.result.map(|summary| summary.added), Ok(1));
    assert_eq!(std::fs::read(to.join("a.jpg")).expect("copied"), b"photo");
    assert!(shell.stops.contains_key(&Kind::Backup), "it can be stopped");
}

#[test]
fn a_web_gallery_is_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    image::RgbImage::new(30, 20).save(folder.path().join("a.png")).expect("a photo");
    let mut shell = shell();
    let making = gallery_of(folder.path().to_path_buf(), "a.png");
    shell.run(Cmd::Library(library::Cmd::Gallery(making)), &egui::Context::default());
    let made = wait_for(&shell.inbox, |msg| match msg {
        Msg::Library(library::Msg::Share(library::share::Msg::Made(made))) => Some(made),
        _ => None,
    });
    let gallery = made.expect("made");
    assert_eq!((gallery.shown, gallery.page.is_file()), (1, true));
    assert!(shell.stops.contains_key(&Kind::Gallery), "it can be stopped");
}

#[test]
fn an_upload_sends_each_copy_into_a_new_drive_folder() {
    let folder = photos_to_upload();
    let answer = br#"{"id":"F1","md5Checksum":"5ae0c1c8a5260bc7b6648f6fbd115c35"}"#;
    let mut shell = shell();
    shell.web = Canned::new(Ok(answer.to_vec()));
    let uploaded = |shell: &mut Shell, name: &str, format| {
        let job = uploading(folder.path().to_path_buf(), name, format);
        shell.run(Cmd::Library(library::Cmd::Upload(Box::new(job))), &egui::Context::default());
        wait_for(&shell.inbox, |msg| match msg {
            Msg::Library(library::Msg::Upload(library::upload::Msg::Uploaded(done))) => Some(done),
            _ => None,
        })
    };
    let original =
        uploaded(&mut shell, "a.jpg", sin_output::export::Format::Original).expect("sent");
    assert_eq!((original.sent, original.link.ends_with("/F1")), (1, true));
    let copy = uploaded(&mut shell, "b.png", sin_output::export::Format::Png).expect("tried");
    assert!(copy.failed[0].contains("not the same"), "Drive answered for another file");
    let broken = uploaded(&mut shell, "a.jpg", sin_output::export::Format::Png).expect("tried");
    assert!(broken.failed[0].contains("not a picture"));
    assert!(shell.stops.contains_key(&Kind::Upload), "it can be stopped");
}

/// A library with a file that is not a picture, and a picture.
fn photos_to_upload() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("temp");
    std::fs::write(folder.path().join("a.jpg"), b"photo").expect("a photo");
    image::RgbImage::new(4, 4).save(folder.path().join("b.png")).expect("a picture");
    folder
}

/// An upload of one file from the library at `root`, already signed in.
fn uploading(
    root: PathBuf,
    name: &str,
    format: sin_output::export::Format,
) -> library::upload::Uploading {
    let item = sin_output::export::ExportItem {
        relative: name.into(),
        rotation: sin_catalog::Rotation::default(),
        develop: sin_catalog::Develop::default(),
        file_name: name.into(),
        xmp: None,
    };
    let options = sin_output::export::ExportOptions {
        folder: PathBuf::new(),
        longest_side: None,
        format,
        watermark: None,
    };
    let signing = signed_in();
    library::upload::Uploading { root, items: vec![item], options, title: "Trip".into(), signing }
}

/// Signed in to Drive for an hour.
fn signed_in() -> library::upload::Signing {
    let tokens = sin_cloud::oauth::Tokens {
        access_token: "t".into(),
        refresh_token: None,
        expires_in: Some(3600),
    };
    let client = sin_cloud::oauth::Client::default();
    let session = Some(sin_cloud::oauth::Session::new(client.clone(), tokens));
    library::upload::Signing { client, session }
}

/// A small gallery of one photo in the library at `root`.
fn gallery_of(root: PathBuf, photo: &str) -> library::share::Making {
    let entry = crate::app::library::testing::entry(photo, "2024:03:01 10:00:00");
    let item = sin_output::gallery::GalleryItem {
        mark: sin_catalog::picks::Mark::of(&entry),
        relative: photo.into(),
        rotation: sin_catalog::Rotation::default(),
        develop: sin_catalog::Develop::default(),
        caption: String::new(),
        when: String::new(),
        xmp: None,
    };
    let options = sin_output::gallery::GalleryOptions {
        parent: root.join("out"),
        title: "Trip".into(),
        side: 64,
        watermark: None,
    };
    library::share::Making { root, items: vec![item], options }
}

#[test]
fn folders_are_added_taken_out_and_watched_in_the_background() {
    let (root, other) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("other"));
    let mut shell = shell();
    let changed = |shell: &Shell| {
        wait_for(&shell.inbox, |msg| match msg {
            Msg::Library(library::Msg::Folders(library::folders::Msg::Changed(folders))) => {
                Some(folders)
            }
            _ => None,
        })
    };
    let (root_path, folder) = (root.path().to_path_buf(), other.path().to_path_buf());
    let add = library::Cmd::AddFolder { root: root_path.clone(), folder: folder.clone() };
    shell.run(Cmd::Library(add), &egui::Context::default());
    assert_eq!(changed(&shell), Ok(vec![folder.clone()]));
    let remove = library::Cmd::RemoveFolder { root: root_path.clone(), folder };
    shell.run(Cmd::Library(remove), &egui::Context::default());
    assert_eq!(changed(&shell), Ok(vec![]));
    shell.run(Cmd::Library(library::Cmd::Watch(vec![root_path])), &egui::Context::default());
    assert!(shell.watcher.is_some());
}

/// Runs a library command and waits for the message that says it ended.
fn ran(shell: &mut Shell, command: library::Cmd, ended: fn(&library::Msg) -> bool) {
    shell.run(Cmd::Library(command), &egui::Context::default());
    wait_for(&shell.inbox, |msg| matches!(&msg, Msg::Library(heard) if ended(heard)).then_some(()));
}

#[test]
fn the_viewer_video_plays_pauses_seeks_and_mutes() {
    let mut shell = shell();
    shell.player = player::Player::new(|| None);
    let ctx = egui::Context::default();
    let path = std::path::PathBuf::from("/nowhere/clip.mp4");
    let showing = |shell: &mut Shell, command| {
        shell.run(Cmd::Library(command), &ctx);
        shell.player.tick(&ctx, &mut shell.gallery);
        let video = shell.gallery.video.as_ref().expect("a video");
        (video.path.clone(), video.playing, video.muted)
    };
    let play = library::Cmd::Play { path: path.clone(), from: 0.0 };
    assert_eq!(showing(&mut shell, play), (path.clone(), true, false));
    assert_eq!(showing(&mut shell, library::Cmd::Pause), (path.clone(), false, false));
    let seek = library::Cmd::Seek { path: path.clone(), at: 0.5 };
    assert_eq!(showing(&mut shell, seek), (path.clone(), false, false));
    assert_eq!(showing(&mut shell, library::Cmd::Mute(true)), (path, false, true));
}
