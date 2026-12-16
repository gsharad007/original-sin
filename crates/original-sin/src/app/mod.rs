//! The whole app: a library browser, the import wizard (phones, cameras,
//! folders, Google Drive and Takeout), and a map, tied together.

pub(crate) mod drive;
pub(crate) mod library;
pub(crate) mod map;
pub(crate) mod phone;
pub(crate) mod tasks;
pub(crate) mod updates;

use std::path::{Path, PathBuf};

use sin_catalog::{Collection, Edit};
use sin_library::devices::Device;

use crate::model::{self as merge, Screen, Side};
use crate::text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Library,
    Import,
    Map,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Library, Self::Import, Self::Map];
}

#[derive(Debug, Default)]
pub struct App {
    pub tab: Tab,
    pub merge: merge::Model,
    pub library: library::Library,
    pub drive: drive::Drive,
    pub map: map::Map,
    pub devices: Vec<Device>,
    pub phone: phone::Phone,
    pub updates: updates::Updates,
    /// A folder looked at for now in place of the library, as when a photo
    /// outside the library was opened. It is never saved as the library.
    pub visiting: Option<PathBuf>,
    /// A photo to show in the viewer once its folder has been read.
    pub opening: Option<PathBuf>,
}

#[derive(Debug)]
pub enum Msg {
    Tab(Tab),
    Merge(merge::Msg),
    Library(library::Msg),
    Drive(drive::Msg),
    Map(map::Msg),
    Phone(phone::Msg),
    Tasks(tasks::Msg),
    Updates(updates::Msg),
    DetectDevices,
    Devices(Vec<Device>),
    UseSource(PathBuf),
    /// Open this photo, or this folder when the flag says so.
    OpenPath(PathBuf, bool),
    /// Stop looking at a folder and go back to the library.
    LeaveVisit,
}

#[derive(Debug)]
#[must_use]
pub enum Cmd {
    Merge(merge::Cmd),
    Library(library::Cmd),
    Drive(drive::Cmd),
    Phone(phone::Cmd),
    Updates(updates::Cmd),
    DetectDevices,
}

impl App {
    #[must_use]
    pub fn new(merge: merge::Model) -> Self {
        Self { merge, ..Self::default() }
    }

    pub fn library_root(&self) -> Option<PathBuf> {
        self.merge.setup_snapshot().library
    }

    /// What to do as the window opens: show the tab it starts on, which
    /// opens the library chosen last time straight away.
    pub fn start(&mut self) -> Vec<Cmd> {
        let mut commands = self.switch(self.tab);
        commands.extend(self.updates.start().map(Cmd::Updates));
        commands
    }

    pub fn step(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Tab(tab) => self.switch(tab),
            Msg::Merge(msg) => self.merge_step(msg),
            Msg::Library(msg) => {
                let commands = self.library.on(msg);
                let commands = commands.into_iter().filter_map(|c| self.signed(c)).collect();
                self.show_opening();
                commands
            }
            Msg::Drive(msg) => self.drive_step(msg),
            Msg::Map(msg) => self.map_step(msg),
            Msg::Phone(msg) => self.phone_step(msg),
            Msg::Tasks(msg) => self.task_step(msg),
            Msg::Updates(msg) => self.updates.on(msg).map(Cmd::Updates).into_iter().collect(),
            other => self.place_step(other),
        }
    }

    /// Where photos come from and which folder is open.
    fn place_step(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Devices(found) => {
                self.devices = found;
                Vec::new()
            }
            Msg::UseSource(path) => {
                self.tab = Tab::Import;
                self.merge_step(merge::Msg::Picked(Side::Takeout, path))
            }
            Msg::OpenPath(path, folder) => self.open_path(path, folder),
            Msg::LeaveVisit => {
                self.visiting = None;
                self.open_library()
            }
            _ => vec![Cmd::DetectDevices],
        }
    }

    /// Hands an upload, or an update of shared albums, the Google sign-in
    /// kept for Drive, or stops it with word of what to set up first.
    fn signed(&mut self, command: library::Cmd) -> Option<Cmd> {
        let kind = match &command {
            library::Cmd::Upload(_) | library::Cmd::Family(_) => command.kind()?,
            _ => return Some(Cmd::Library(command)),
        };
        if !self.drive.client.is_set() {
            self.library.tasks.finish(kind);
            self.library.notice = Some(text::DRIVE_FIRST.to_owned());
            return None;
        }
        let signing = library::upload::Signing {
            client: self.drive.client.clone(),
            session: self.drive.session.clone(),
        };
        Some(Cmd::Library(with_signing(command, signing)))
    }

    fn switch(&mut self, tab: Tab) -> Vec<Cmd> {
        self.tab = tab;
        match tab {
            Tab::Import => vec![Cmd::DetectDevices],
            Tab::Library | Tab::Map => self.open_library(),
        }
    }

    /// Opens a photo, or a folder, as when one is double-clicked. A photo in
    /// the library shows there; anything else is looked at where it is,
    /// and does not become the library.
    pub fn open_path(&mut self, path: PathBuf, folder: bool) -> Vec<Cmd> {
        let photo = (!folder).then(|| path.clone());
        let Some(place) = (if folder { Some(path) } else { path.parent().map(Path::to_path_buf) })
        else {
            return Vec::new();
        };
        let library = self.library_root().filter(|root| place.starts_with(root));
        self.visiting = if library.is_some() { None } else { Some(place) };
        self.opening = photo;
        self.tab = Tab::Library;
        let commands = self.open_library();
        self.show_opening();
        commands
    }

    /// Shows the photo that was opened, once its folder has been read.
    fn show_opening(&mut self) {
        if self.opening.is_none() || !self.library.is_open() {
            return;
        }
        let (Some(photo), Some(root)) = (self.opening.take(), self.library.root.clone()) else {
            return;
        };
        let found = photo.strip_prefix(&root).ok().and_then(|path| self.library.catalog.find(path));
        if let Some(at) = found {
            drop(self.library.on(library::browse::Msg::Show(Collection::All).into()));
            drop(self.library.on(library::viewer::Msg::Open(at).into()));
        }
    }

    /// Opens the folder being looked at, or else the library chosen in the
    /// import wizard, unless already open.
    fn open_library(&mut self) -> Vec<Cmd> {
        let Some(root) = self.visiting.clone().or_else(|| self.library_root()) else {
            return Vec::new();
        };
        let current = self.library.root.as_ref() == Some(&root);
        if current && self.library.status != library::Status::Closed {
            return Vec::new();
        }
        self.library
            .on(library::load::Msg::Open(root).into())
            .into_iter()
            .map(Cmd::Library)
            .collect()
    }

    /// Progress, stopping and the last word from background work, whichever
    /// part of the app started it.
    fn task_step(&mut self, msg: tasks::Msg) -> Vec<Cmd> {
        match msg {
            tasks::Msg::Progress(kind, done, total) => {
                self.library.tasks.progress(kind, done, total);
                Vec::new()
            }
            tasks::Msg::Stop(kind) if kind.stoppable() => self.stop(kind),
            tasks::Msg::Stop(_) => Vec::new(),
            tasks::Msg::Dismiss => {
                self.library.notice = None;
                Vec::new()
            }
        }
    }

    /// Asks whichever part of the app runs the work to stop it.
    fn stop(&mut self, kind: tasks::Kind) -> Vec<Cmd> {
        self.library.tasks.stopping(kind);
        match kind {
            tasks::Kind::Compare | tasks::Kind::Import => {
                self.merge_step(merge::Msg::CancelRequested)
            }
            tasks::Kind::Drive => self.drive_step(drive::Msg::Cancel),
            tasks::Kind::Phone => self.phone_step(phone::Msg::Cancel),
            _ => vec![Cmd::Library(library::Cmd::Stop(kind))],
        }
    }

    /// Keeps the import and Drive downloads in the task list, and says how
    /// they went when they end.
    fn track_imports(&mut self) {
        for (kind, done, total) in self.import_counts() {
            let tasks = &mut self.library.tasks;
            match (tasks.is_running(kind), total) {
                (true, None) => {
                    tasks.finish(kind);
                    self.library.notice = self.told(kind).or_else(|| self.library.notice.take());
                }
                (false, None) => {}
                (false, Some(total)) => {
                    tasks.start(kind, total);
                    tasks.progress(kind, done, total);
                }
                (true, Some(total)) => tasks.progress(kind, done, total),
            }
        }
    }

    /// How far comparing, importing and downloading have got; no total when
    /// one is not under way.
    fn import_counts(&self) -> [(tasks::Kind, usize, Option<usize>); 4] {
        let counted = |progress: Option<&sin_engine::Progress>| {
            progress.map_or((0, Some(0)), |p| (p.done, Some(p.total)))
        };
        let (compare, import) = match &self.merge.screen {
            Screen::Scanning(s) => (counted(s.progress.as_ref()), (0, None)),
            Screen::Absolving(a) => ((0, None), counted(a.progress.as_ref())),
            _ => ((0, None), (0, None)),
        };
        let drive = match self.drive.stage {
            drive::Stage::Downloading { done, total, .. } => (done, Some(total)),
            _ => (0, None),
        };
        let phone = self.phone.progress().map_or((0, None), |(done, total)| (done, Some(total)));
        [
            (tasks::Kind::Compare, compare.0, compare.1),
            (tasks::Kind::Import, import.0, import.1),
            (tasks::Kind::Drive, drive.0, drive.1),
            (tasks::Kind::Phone, phone.0, phone.1),
        ]
    }

    /// What to tell the user when an import or a download ends.
    fn told(&self, kind: tasks::Kind) -> Option<String> {
        match (kind, &self.merge.screen, &self.drive.stage) {
            (tasks::Kind::Import, Screen::Finished(finished), _) => {
                let summary = finished.summary();
                let failed = unless_none(summary.failed, "could not be copied; see Import.");
                Some(format!("Imported {} files.{failed}", text::count(summary.copied)))
            }
            (tasks::Kind::Drive, _, drive::Stage::Done { saved, failed, .. }) => {
                let failed = unless_none(failed.len(), "failed.");
                Some(format!("Downloaded {} files from Google Drive.{failed}", text::count(*saved)))
            }
            (tasks::Kind::Phone, ..) => phone::told(&self.phone.stage),
            _ => None,
        }
    }

    fn merge_step(&mut self, msg: merge::Msg) -> Vec<Cmd> {
        let finished = matches!(msg, merge::Msg::Absolved(_));
        let chose_library = matches!(msg, merge::Msg::Picked(Side::Library, _));
        if chose_library {
            self.visiting = None;
        }
        let mut commands: Vec<Cmd> = self.merge.step(msg).into_iter().map(Cmd::Merge).collect();
        if chose_library && self.tab != Tab::Import {
            commands.extend(self.open_library());
        }
        self.track_imports();
        if finished {
            commands.extend(self.after_import());
        }
        commands
    }

    /// Once an import ends: drops a phone's copies if they all went in, and
    /// reads the library again if it is the one open.
    fn after_import(&mut self) -> Vec<Cmd> {
        let Screen::Finished(done) = &self.merge.screen else { return Vec::new() };
        let summary = done.summary();
        let clean = summary.failed == 0 && summary.left_out == 0;
        let mut commands: Vec<Cmd> =
            self.phone.imported(&done.request.takeout, clean).map(Cmd::Phone).into_iter().collect();
        if self.library.root.is_some() && self.library.root == self.library_root() {
            let reload = self.library.on(library::load::Msg::Reload.into());
            commands.extend(reload.into_iter().map(Cmd::Library));
        }
        commands
    }

    fn drive_step(&mut self, msg: drive::Msg) -> Vec<Cmd> {
        let (commands, effect) = self.drive.on(msg);
        self.track_imports();
        let mut commands: Vec<Cmd> = commands.into_iter().map(Cmd::Drive).collect();
        if let drive::Effect::UseSource(folder) = effect {
            commands.extend(self.step(Msg::UseSource(folder)));
        }
        commands
    }

    fn phone_step(&mut self, msg: phone::Msg) -> Vec<Cmd> {
        let (commands, effect) = self.phone.on(msg);
        self.track_imports();
        let mut commands: Vec<Cmd> = commands.into_iter().map(Cmd::Phone).collect();
        if let phone::Effect::UseSource(folder) = effect {
            commands.extend(self.step(Msg::UseSource(folder)));
        }
        commands
    }

    fn map_step(&mut self, msg: map::Msg) -> Vec<Cmd> {
        match self.map.on(msg) {
            map::Effect::None => Vec::new(),
            map::Effect::Fit(size) => {
                let places = self.shown_places();
                self.map.fit(&places, size);
                Vec::new()
            }
            map::Effect::Show(members) => self.show_on_map_click(&members),
            map::Effect::Place(place) => {
                let edit = library::edit::Msg::Apply(Edit::Place(Some(place)));
                self.library.on(edit.into()).into_iter().map(Cmd::Library).collect()
            }
        }
    }

    fn shown_places(&self) -> Vec<sin_core::Place> {
        let entries = self.library.shown.iter().filter_map(|&at| self.library.catalog.get(at));
        entries.filter_map(sin_catalog::Entry::place).collect()
    }

    fn show_on_map_click(&mut self, members: &[usize]) -> Vec<Cmd> {
        let entries = members.iter().filter_map(|&at| self.library.catalog.get(at));
        let paths = entries.map(|entry| entry.path().to_path_buf()).collect();
        self.tab = Tab::Library;
        drop(self.library.on(library::browse::Msg::Show(Collection::Paths(paths)).into()));
        Vec::new()
    }
}

macro_rules! into_app {
    ($($module:path => $variant:ident),*) => {
        $(impl From<$module> for Msg {
            fn from(msg: $module) -> Self {
                Self::$variant(msg)
            }
        })*
    };
}

macro_rules! into_library {
    ($($module:path),*) => {
        $(impl From<$module> for Msg {
            fn from(msg: $module) -> Self {
                Self::Library(library::Msg::from(msg))
            }
        })*
    };
}

into_app!(
    merge::Msg => Merge,
    library::Msg => Library,
    drive::Msg => Drive,
    map::Msg => Map,
    phone::Msg => Phone,
    tasks::Msg => Tasks,
    updates::Msg => Updates
);

into_library!(
    library::load::Msg,
    library::browse::Msg,
    library::viewer::Msg,
    library::edit::Msg,
    library::tools::Msg,
    library::retouch::Msg,
    library::faces::Msg,
    library::organise::Msg,
    library::things::Msg,
    library::writing::Msg,
    library::judging::Msg,
    library::colours::Msg,
    library::describe::Msg,
    library::print::Msg,
    library::collage::Msg,
    library::merge::Msg,
    library::stitch::Msg,
    library::prints::Msg,
    library::slideshow::Msg,
    library::growing::Msg,
    library::backup::Msg,
    library::share::Msg,
    library::upload::Msg,
    library::family::Msg,
    library::folders::Msg,
    library::rights::Msg,
    library::video::Msg,
    library::writeback::Msg,
    library::sorting::Msg
);

/// The command, signed in to Google Drive if it uses it.
fn with_signing(command: library::Cmd, signing: library::upload::Signing) -> library::Cmd {
    match command {
        library::Cmd::Upload(mut uploading) => {
            uploading.signing = signing;
            library::Cmd::Upload(uploading)
        }
        library::Cmd::Family(mut updating) => {
            updating.signing = signing;
            library::Cmd::Family(updating)
        }
        other => other,
    }
}

/// " {count} {words}", or nothing when the count is nought.
fn unless_none(count: usize, words: &str) -> String {
    if count == 0 { String::new() } else { format!(" {} {words}", text::count(count)) }
}

#[cfg(test)]
mod tests;
