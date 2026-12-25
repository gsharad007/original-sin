//! The whole app: a library browser, the import wizard (phones, cameras,
//! folders, Google Drive and Takeout), and a map, tied together.

pub(crate) mod drive;
pub(crate) mod home;
pub(crate) mod keymap;
pub(crate) mod library;
pub(crate) mod map;
pub(crate) mod palette;
pub(crate) mod phone;
pub(crate) mod restore;
pub(crate) mod tasks;
pub(crate) mod updates;

use std::path::{Path, PathBuf};

use sin_catalog::{Collection, Edit};
use sin_devices::Device;

use crate::model::{self as merge, Side};
use crate::text;

mod imports;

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
    /// Whether phones and cameras are being looked for.
    pub looking: bool,
    pub phone: phone::Phone,
    pub home: home::Home,
    /// Restoring from a backup, while its dialog is open.
    pub restore: Option<restore::Restore>,
    pub updates: updates::Updates,
    /// A folder looked at for now in place of the library, as when a photo
    /// outside the library was opened. It is never saved as the library.
    pub visiting: Option<PathBuf>,
    /// A photo to show in the viewer once its folder has been read.
    pub opening: Option<PathBuf>,
    /// The list that finds any action or collection, while it is open.
    pub palette: Option<palette::Palette>,
    /// Whether the sheet of keys is on show.
    pub keys: bool,
    /// Which keys do what, and the list of them while it is changed.
    pub keymap: keymap::Keymap,
    pub changing: Option<keymap::Changing>,
    /// The computer's own pictures folder, offered as the first library.
    pub pictures: Option<PathBuf>,
}

#[derive(Debug)]
pub enum Msg {
    Tab(Tab),
    Merge(merge::Msg),
    Library(library::Msg),
    Drive(drive::Msg),
    Map(map::Msg),
    Phone(phone::Msg),
    Home(home::Msg),
    Tasks(tasks::Msg),
    Restore(restore::Msg),
    Updates(updates::Msg),
    DetectDevices,
    Devices(Vec<Device>),
    UseSource(PathBuf),
    /// Open this photo, or this folder when the flag says so.
    OpenPath(PathBuf, bool),
    /// Stop looking at a folder and go back to the library.
    LeaveVisit,
    Palette(palette::Msg),
    /// Shows the sheet of keys, or puts it away.
    Keys(bool),
    Keymap(keymap::Msg),
}

#[derive(Debug)]
#[must_use]
pub enum Cmd {
    Merge(merge::Cmd),
    Library(library::Cmd),
    Drive(drive::Cmd),
    Phone(phone::Cmd),
    Home(home::Cmd),
    Restore(restore::Cmd),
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
        commands.extend(self.home.start().map(Cmd::Home));
        commands
    }

    pub fn step(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Tab(tab) => self.switch(tab),
            Msg::Merge(msg) => self.merge_step(msg),
            Msg::Library(msg) => self.library_step(msg),
            Msg::Map(msg) => self.map_step(msg),
            Msg::Tasks(msg) => self.task_step(msg),
            Msg::Drive(_) | Msg::Phone(_) | Msg::Home(_) | Msg::Restore(_) => self.bringing(msg),
            Msg::Updates(msg) => self.updates.on(msg).map(Cmd::Updates).into_iter().collect(),
            Msg::Palette(_) | Msg::Keys(_) | Msg::Keymap(_) => self.over(msg),
            other => self.place_step(other),
        }
    }

    fn library_step(&mut self, msg: library::Msg) -> Vec<Cmd> {
        let commands = self.library.on(msg);
        let commands = commands.into_iter().filter_map(|c| self.signed(c)).collect();
        self.show_opening();
        commands
    }

    /// Where photos come from and which folder is open.
    fn place_step(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Devices(found) => {
                (self.devices, self.looking) = (found, false);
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
            _ => self.look_for_devices(),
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

    fn look_for_devices(&mut self) -> Vec<Cmd> {
        self.looking = true;
        vec![Cmd::DetectDevices]
    }

    fn switch(&mut self, tab: Tab) -> Vec<Cmd> {
        self.tab = tab;
        match tab {
            Tab::Import => self.look_for_devices(),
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
        let open = self.library.status != library::Status::Closed;
        if open && self.library.root.as_ref() == Some(&root) {
            return Vec::new();
        }
        self.tell_library(library::load::Msg::Open(root))
    }

    /// Progress, stopping and the last word from background work, whichever
    /// part of the app started it.
    fn task_step(&mut self, msg: tasks::Msg) -> Vec<Cmd> {
        match msg {
            tasks::Msg::Progress(kind, done, total) => {
                self.library.tasks.progress(kind, done, total);
            }
            tasks::Msg::Stop(kind) if kind.stoppable() => return self.stop(kind),
            tasks::Msg::Stop(_) => {}
            tasks::Msg::Dismiss => self.library.notice = None,
        }
        Vec::new()
    }

    /// Tells the library something that needs no sign-in.
    fn tell_library(&mut self, msg: impl Into<library::Msg>) -> Vec<Cmd> {
        self.library.on(msg.into()).into_iter().map(Cmd::Library).collect()
    }

    /// Asks whichever part of the app runs the work to stop it.
    fn stop(&mut self, kind: tasks::Kind) -> Vec<Cmd> {
        self.library.tasks.stopping(kind);
        self.library.forget_studies(kind);
        match kind {
            tasks::Kind::Compare | tasks::Kind::Import => {
                self.merge_step(merge::Msg::CancelRequested)
            }
            tasks::Kind::Drive => self.drive_step(drive::Msg::Cancel),
            tasks::Kind::Phone => self.phone_step(phone::Msg::Cancel),
            tasks::Kind::Restore => vec![Cmd::Restore(restore::Cmd::Stop)],
            _ => vec![Cmd::Library(library::Cmd::Stop(kind))],
        }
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
                self.tell_library(library::edit::Msg::Apply(Edit::Place(Some(place))))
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
    home::Msg => Home,
    tasks::Msg => Tasks,
    restore::Msg => Restore,
    updates::Msg => Updates,
    palette::Msg => Palette,
    keymap::Msg => Keymap
);

into_library!(
    library::load::Msg,
    library::browse::Msg,
    library::alikes::Msg,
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
    library::sorting::Msg,
    library::looks::Msg,
    library::studying::Msg,
    library::naming::Msg,
    library::relatives::Msg,
    library::codes::Msg,
    library::picks::Msg,
    library::remake::Msg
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
