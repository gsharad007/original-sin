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
mod source;
pub(crate) mod tasks;
pub(crate) mod updates;

use std::path::{Path, PathBuf};

use sin_catalog::{Collection, Edit};
use sin_devices::Device;

use crate::model as merge;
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
    /// The folders added to the library, kept while another is looked at.
    pub added: Vec<PathBuf>,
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
            Msg::UseSource(folder) => self.use_source(folder),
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
            Tab::Import => {
                let looks = self.looks_before_import();
                self.look_for_devices().into_iter().chain(looks).collect()
            }
            Tab::Library | Tab::Map => self.open_library(),
        }
    }

    /// What may have changed since the last import: the library's folders
    /// and the zips beside the one chosen, which may be from an earlier day.
    fn looks_before_import(&self) -> Vec<Cmd> {
        let look = self.library_root().map(merge::Cmd::LookAt);
        let count = match &self.merge.screen {
            merge::Screen::Setup(setup) => setup.count_parts(),
            _ => None,
        };
        look.into_iter().chain(count).map(Cmd::Merge).collect()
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
        self.know_added();
        self.visiting = if self.is_of_the_library(&place) { None } else { Some(place) };
        self.opening = photo;
        self.tab = Tab::Library;
        let commands = self.open_library();
        self.show_opening();
        commands
    }

    /// Notes the folders added to the library while it is the one open.
    fn know_added(&mut self) {
        if self.visiting.is_none() && self.library.is_open() {
            let folders = self.library.folders.iter();
            self.added = folders.map(|(folder, _)| folder.clone()).collect();
        }
    }

    /// Whether the library has the photos in this folder, in its own or in
    /// one added to it.
    fn is_of_the_library(&self, place: &Path) -> bool {
        self.library_root().is_some_and(|root| {
            place.starts_with(root) || self.added.iter().any(|folder| place.starts_with(folder))
        })
    }

    /// Shows the photo that was opened, once its folder has been read.
    fn show_opening(&mut self) {
        if self.opening.is_none() || !self.library.is_open() {
            return;
        }
        let (Some(photo), Some(root)) = (self.opening.take(), self.library.root.clone()) else {
            return;
        };
        let path = photo.strip_prefix(&root).unwrap_or(&photo);
        if let Some(at) = self.library.catalog.find(path) {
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
