//! The only place that does anything: runs commands on threads, loads
//! pictures, and feeds the results back to the pure app as messages.

mod clock;
mod dialogs;
mod drive;
mod frame;
mod home;
mod library;
mod loader;
mod merge;
mod phone;
mod player;
mod restore;
mod speaker;
mod system;
mod updates;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use eframe::egui;
use sin_engine::Cancel;

use crate::app::library::load;
use crate::app::tasks::{self, Kind};
use crate::app::{App, Cmd, Msg};
use crate::gallery::Gallery;
use crate::{settings, theme};
use library::Kept;

/// Sends a message back to the app and wakes the window.
#[derive(Clone)]
pub(crate) struct Post {
    outbox: Sender<Msg>,
    ctx: egui::Context,
}

impl Post {
    pub(crate) fn send(&self, msg: impl Into<Msg>) {
        drop(self.outbox.send(msg.into()));
        self.ctx.request_repaint();
    }

    /// Tells the app how far work of this kind has got.
    pub(crate) fn progress(&self, kind: Kind) -> impl Fn(usize, usize) + Sync + '_ {
        move |done, total| self.send(tasks::Msg::Progress(kind, done, total))
    }

    /// Tells the app how many of `total` pieces of work of this kind are
    /// done.
    pub(crate) fn done_of(&self, kind: Kind, total: usize) -> impl Fn(usize) + Sync + '_ {
        move |done| self.send(tasks::Msg::Progress(kind, done, total))
    }
}

/// Hands what making thumbnails ahead tells on to the app: what the cache
/// holds, and progress for the status line.
fn thumbnails_told(post: Post) -> loader::Tell {
    Arc::new(move |told| match told {
        loader::Told::Usage(usage) => post.send(load::Msg::Cache(usage)),
        loader::Told::Large(usage) => post.send(load::Msg::Large(usage)),
        loader::Told::Progress(done, total) => {
            post.send(tasks::Msg::Progress(Kind::Thumbnails, done, total));
        }
    })
}

/// Whether the work takes the library as it is on disk, and so waits until
/// every save is there.
const fn takes_it_as_saved(command: &crate::app::library::Cmd) -> bool {
    use crate::app::library::Cmd as Library;
    matches!(command, Library::Open { .. } | Library::Backup { .. } | Library::Retell { .. })
}

pub(crate) fn detach(job: impl FnOnce() + Send + 'static) {
    drop(thread::spawn(job));
}

/// Where thumbnails, scans, tiles and place names are kept between runs.
pub(crate) fn cache_folder() -> Option<PathBuf> {
    eframe::storage_dir(crate::text::TITLE)
}

/// Where the scans of the photos are kept between runs.
pub(crate) fn scans() -> Option<PathBuf> {
    cache_folder().map(|cache| sin_library::scans(&cache))
}

/// The network: the real one, except in tests, which never reach it.
fn network() -> Arc<dyn sin_cloud::http::Transport> {
    #[cfg(not(test))]
    return Arc::new(sin_cloud::http::Web::default());
    #[cfg(test)]
    tests::Canned::new(Err(sin_cloud::http::Failure::Network("tests stay offline".into())))
}

/// The window: the pure app, the work it starts, and the messages coming
/// back.
pub struct Shell {
    app: App,
    inbox: Receiver<Msg>,
    outbox: Sender<Msg>,
    merge_cancel: Cancel,
    /// The way to stop each kind of library work last started.
    stops: HashMap<Kind, Cancel>,
    phone_stop: Cancel,
    home: home::Home,
    restore_stop: Cancel,
    drive_stop: Cancel,
    web: Arc<dyn sin_cloud::http::Transport>,
    writer: library::Writer,
    gallery: Gallery,
    /// The library's added folders, and whether each was there, when the
    /// pictures in the gallery were asked for.
    folders: Vec<(PathBuf, bool)>,
    loader: loader::Loader,
    /// Reads descriptions to search by, on a worker of its own.
    describer: Sender<Option<String>>,
    /// Watches the open library's folders; dropped to stop.
    watcher: Option<Sender<()>>,
    /// Plays the video in the viewer.
    player: player::Player,
}

impl Shell {
    /// The window's shell, opening `given` (a photo or folder named on
    /// the command line) if there is one.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, given: Option<PathBuf>) -> Self {
        theme::apply(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let app =
            settings::restore_app(|key| cc.storage.and_then(|storage| storage.get_string(key)));
        let mut shell = Self::with_app(app, &cc.egui_ctx);
        shell.find_card(&cc.egui_ctx);
        let opened = given.map(|path| shell.open_given(path));
        for command in opened.unwrap_or_default().into_iter().chain(shell.app.start()) {
            shell.run(command, &cc.egui_ctx);
        }
        shell
    }

    /// Opens what was named on the command line, in the library if that has
    /// it. The folders added to the library are not known before it is read,
    /// so they are looked up.
    fn open_given(&mut self, path: PathBuf) -> Vec<Cmd> {
        let library = self.app.library_root();
        self.app.added = library.map(|root| sin_library::folders::load(&root)).unwrap_or_default();
        let is_folder = path.is_dir();
        self.app.open_path(path, is_folder)
    }

    /// Looks for a graphics card to draw edits with, as `SIN_GPU` allows.
    fn find_card(&mut self, ctx: &egui::Context) {
        let post = self.post(ctx);
        let setting = std::env::var("SIN_GPU").ok();
        let found = move |name| post.send(load::Msg::Card(name));
        self.loader.find_card(setting, found);
    }

    #[expect(clippy::too_many_lines, reason = "one line per field")]
    fn with_app(mut app: App, ctx: &egui::Context) -> Self {
        app.library.today = system::today();
        app.pictures = system::pictures();
        let is_flatpak = std::env::var_os("FLATPAK_ID").is_some();
        app.updates.way = updates::way_of(is_flatpak, sin_update::Installed::find().is_some());
        let (outbox, inbox) = channel();
        let web = network();
        let post = Post { outbox: outbox.clone(), ctx: ctx.clone() };
        let loader = loader::Loader::start(ctx, cache_folder(), Arc::clone(&web), &app.map.server);
        Self {
            app,
            inbox,
            outbox,
            merge_cancel: Cancel::default(),
            stops: HashMap::new(),
            phone_stop: Cancel::default(),
            home: home::Home::default(),
            restore_stop: Cancel::default(),
            drive_stop: Cancel::default(),
            web,
            writer: library::Writer::start(post.clone()),
            describer: library::describing::reader(post, library::describing::in_cache),
            watcher: None,
            gallery: Gallery::default(),
            folders: Vec::new(),
            loader,
            player: player::Player::new(speaker::Speaker::open),
        }
    }

    fn post(&self, ctx: &egui::Context) -> Post {
        Post { outbox: self.outbox.clone(), ctx: ctx.clone() }
    }

    fn apply(&mut self, msg: Msg, ctx: &egui::Context) {
        for command in self.app.step(msg) {
            self.run(command, ctx);
        }
    }

    fn run(&mut self, command: Cmd, ctx: &egui::Context) {
        let post = self.post(ctx);
        match command {
            Cmd::Merge(command) => merge::run(command, post, &mut self.merge_cancel),
            Cmd::Library(command) => self.run_library(command, post),
            Cmd::Drive(command) => {
                drive::run(command, post, &mut self.drive_stop, Arc::clone(&self.web));
            }
            Cmd::Phone(command) => phone::run(command, post, &mut self.phone_stop),
            Cmd::Home(command) => self.home.run(command, (post, &self.app)),
            Cmd::Restore(command) => {
                restore::run(command, post, (&mut self.restore_stop, &self.writer));
            }
            Cmd::Updates(command) => updates::run(command, post, Arc::clone(&self.web)),
            Cmd::DetectDevices => {
                detach(move || post.send(Msg::Devices(sin_devices::detect())));
            }
        }
    }

    fn run_library(&mut self, command: crate::app::library::Cmd, post: Post) {
        use crate::app::library::Cmd as Library;
        let Some(command) = self.save(command) else { return };
        match command {
            Library::MakeThumbnails(making) => {
                self.loader.make_ahead(making, thumbnails_told(post));
            }
            Library::Stop(kind) => self.stop(kind, &post),
            command @ (Library::Play { .. }
            | Library::Pause
            | Library::Seek { .. }
            | Library::Mute(_)) => self.play(command),
            command @ (Library::Read(_) | Library::Watch(_)) => self.keep_up(command, post),
            other => self.detach_library(other, post),
        }
    }

    /// Starts library work on its own thread, which the stop button for its
    /// kind can stop. A library is read and backed up once every save is on
    /// disk.
    fn detach_library(&mut self, command: crate::app::library::Cmd, post: Post) {
        let stop = Cancel::default();
        self.stops.extend(command.kind().map(|kind| (kind, stop.clone())));
        let web = Arc::clone(&self.web);
        if takes_it_as_saved(&command) {
            let with = (post, stop, web);
            self.writer.then(move |unsaved| library::run_once_saved(command, unsaved, with));
        } else {
            library::run(command, post, stop, web);
        }
    }

    /// Plays, pauses, seeks and mutes the video in the viewer.
    fn play(&mut self, command: crate::app::library::Cmd) {
        use crate::app::library::Cmd as Library;
        match command {
            Library::Play { path, from } => self.player.play(path, from),
            Library::Pause => self.player.pause(),
            Library::Seek { path, at } => self.player.seek(path, at),
            Library::Mute(muted) => self.player.mute(muted),
            _ => {}
        }
    }

    /// Hands writes to files to the writer thread, which does them in turn.
    fn save(&self, command: crate::app::library::Cmd) -> Option<crate::app::library::Cmd> {
        use crate::app::library::Cmd as Library;
        match command {
            Library::Write { root, items } => self.writer.write((root, scans()), items),
            Library::SaveAlbums { root, albums } => self.writer.albums(root, albums),
            Library::SaveShares { root, shares } => self.writer.shares(root, shares),
            Library::KeepUpdates { root, updates } => self.writer.updates(root, updates),
            Library::KeepGains { root, gains } => self.writer.gains(root, gains),
            Library::SaveThings(things) => self.writer.cache(Kept::Things(things), cache_folder()),
            Library::SaveFaces(faces) => self.writer.cache(Kept::Faces(faces), cache_folder()),
            Library::Organise { root, job } => self.writer.organise((root, scans()), job),
            other => return Some(other),
        }
        None
    }

    /// Hands work to the threads that keep running beside the app: reading
    /// descriptions and watching the library's folders.
    fn keep_up(&mut self, command: crate::app::library::Cmd, post: Post) {
        use crate::app::library::Cmd as Library;
        match command {
            Library::Read(text) => drop(self.describer.send(text)),
            Library::Watch(folders) => {
                self.watcher =
                    Some(library::watching::watch(folders, library::watching::EVERY, post));
            }
            _ => {}
        }
    }

    /// Stops library work: thumbnails at once, the rest when they next
    /// look at their stop token.
    fn stop(&self, kind: Kind, post: &Post) {
        if kind == Kind::Thumbnails {
            self.loader.stop_ahead();
            post.send(tasks::Msg::Progress(Kind::Thumbnails, 0, 0));
        } else if let Some(stop) = self.stops.get(&kind) {
            stop.request();
        }
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.take(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        for (key, value) in settings::app_pairs(&self.app) {
            storage.set_string(key, value);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
