//! The whole app: a library browser, the import wizard (phones, cameras,
//! folders, Google Drive and Takeout), and a map, tied together.

pub mod drive;
pub mod library;
pub mod map;

use std::path::PathBuf;

use sin_catalog::{Collection, Edit};
use sin_library::devices::Device;

use crate::model::{self as merge, Screen, Side};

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
}

#[derive(Debug)]
pub enum Msg {
    Tab(Tab),
    Merge(merge::Msg),
    Library(library::Msg),
    Drive(drive::Msg),
    Map(map::Msg),
    DetectDevices,
    Devices(Vec<Device>),
    UseSource(PathBuf),
}

#[derive(Debug)]
#[must_use]
pub enum Cmd {
    Merge(merge::Cmd),
    Library(library::Cmd),
    Drive(drive::Cmd),
    DetectDevices,
}

impl App {
    pub fn new(merge: merge::Model) -> Self {
        Self { merge, ..Self::default() }
    }

    pub fn library_root(&self) -> Option<PathBuf> {
        self.merge.setup_snapshot().library
    }

    /// What to do as the window opens: show the tab it starts on, which
    /// opens the library chosen last time straight away.
    pub fn start(&mut self) -> Vec<Cmd> {
        self.switch(self.tab)
    }

    pub fn step(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Tab(tab) => self.switch(tab),
            Msg::Merge(msg) => self.merge_step(msg),
            Msg::Library(msg) => self.library.on(msg).into_iter().map(Cmd::Library).collect(),
            Msg::Drive(msg) => self.drive_step(msg),
            Msg::Map(msg) => self.map_step(msg),
            Msg::DetectDevices => vec![Cmd::DetectDevices],
            Msg::Devices(found) => {
                self.devices = found;
                Vec::new()
            }
            Msg::UseSource(path) => {
                self.tab = Tab::Import;
                self.merge_step(merge::Msg::Picked(Side::Takeout, path))
            }
        }
    }

    fn switch(&mut self, tab: Tab) -> Vec<Cmd> {
        self.tab = tab;
        match tab {
            Tab::Import => vec![Cmd::DetectDevices],
            Tab::Library | Tab::Map => self.open_library(),
        }
    }

    /// Opens the library chosen in the import wizard, unless already open.
    fn open_library(&mut self) -> Vec<Cmd> {
        let Some(root) = self.library_root() else { return Vec::new() };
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

    fn merge_step(&mut self, msg: merge::Msg) -> Vec<Cmd> {
        let finished = matches!(msg, merge::Msg::Absolved(_));
        let chose_library = matches!(msg, merge::Msg::Picked(Side::Library, _));
        let mut commands: Vec<Cmd> = self.merge.step(msg).into_iter().map(Cmd::Merge).collect();
        if chose_library && self.tab != Tab::Import {
            commands.extend(self.open_library());
        }
        let reopen = finished && matches!(self.merge.screen, Screen::Finished(_));
        if reopen && self.library.root.is_some() && self.library.root == self.library_root() {
            commands.extend(
                self.library.on(library::load::Msg::Reload.into()).into_iter().map(Cmd::Library),
            );
        }
        commands
    }

    fn drive_step(&mut self, msg: drive::Msg) -> Vec<Cmd> {
        let (commands, effect) = self.drive.on(msg);
        let mut commands: Vec<Cmd> = commands.into_iter().map(Cmd::Drive).collect();
        if let drive::Effect::UseSource(folder) = effect {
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

into_app!(merge::Msg => Merge, library::Msg => Library, drive::Msg => Drive, map::Msg => Map);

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
    library::print::Msg,
    library::collage::Msg
);

#[cfg(test)]
mod tests;
