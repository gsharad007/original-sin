use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::Mutex;
use std::time::Duration;

use eframe::Storage as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_cloud::http::{Failure, Request};

use super::*;
use crate::app::{Tab, library};
use crate::model::{self as merge, Side};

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

    fn stream(&self, request: &Request, sink: &mut dyn std::io::Write) -> Result<u64, Failure> {
        let body = self.fetch(request)?;
        sink.write_all(&body)?;
        Ok(body.len() as u64)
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

pub(crate) fn wait_for<T>(inbox: &Receiver<Msg>, pick: impl Fn(Msg) -> Option<T>) -> T {
    std::iter::from_fn(|| inbox.recv_timeout(Duration::from_secs(20)).ok())
        .find_map(pick)
        .expect("message")
}

fn shell() -> Shell {
    Shell::with_app(App::default(), &egui::Context::default())
}

#[test]
fn the_window_draws_every_tab_and_takes_background_messages() {
    let mut harness =
        Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(|cc| Shell::new(cc));
    harness.get_by_label("Choose library folder…");
    harness.get_by_label("Import").click();
    harness.run();
    harness.get_by_label("Import from");
    harness.get_by_label("Map").click();
    harness.run();
    let outbox = harness.state().outbox.clone();
    outbox.send(merge::Msg::Picked(Side::Library, "/photos".into()).into()).expect("sent");
    // One frame takes the message in; running to rest would wait on the
    // background work it starts, which depends on how busy the machine is.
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
            items: vec![("a.jpg".into(), meta)],
        }),
        &ctx,
    );
    assert_eq!(saved_result(&shell), Ok(1));
    assert!(sin_library::read_meta(folder.path(), "a.jpg".as_ref()).favorite);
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
    let none = library::Cmd::MakeThumbnails { root: "/lib".into(), photos: Vec::new(), limit: 0 };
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
