//! Batch tools: export, contact sheets, geotagging from a GPS track or a
//! location history, Picasa import, look-alike detection and naming places.

mod geotag;

use std::collections::HashMap;
use std::path::PathBuf;

use sin_catalog::Collection;
use sin_catalog::gpx::Track;
use sin_catalog::places::Gazetteer;
use sin_core::{ContentHash, MediaKind, VisualHash};
use sin_library::PicasaImport;
use sin_output::export::Format;
use sin_output::watermark::Corner;

use super::history::Step;
use super::{Cmd, Library};
use crate::app::tasks::Kind;

mod export;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Export,
    ContactSheet,
    /// A web gallery of the chosen photos, in a folder of its own.
    Gallery,
    /// Copies of the chosen photos, in a new Google Drive folder.
    Upload,
    Geotag,
    Picasa,
    LookAlikes,
    NamePlaces,
    ShowInFolder,
    OpenFile,
}

impl Tool {
    /// The background work the tool starts, if any.
    const fn kind(self) -> Option<Kind> {
        match self {
            Self::Export => Some(Kind::Export),
            Self::ContactSheet => Some(Kind::Sheet),
            Self::Gallery => Some(Kind::Gallery),
            Self::Upload => Some(Kind::Upload),
            Self::Picasa => Some(Kind::Picasa),
            Self::LookAlikes => Some(Kind::LookAlikes),
            Self::NamePlaces => Some(Kind::Places),
            Self::Geotag | Self::ShowInFolder | Self::OpenFile => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Export,
    ContactSheet,
    /// The folder the chosen photos move to.
    MoveTo,
    /// The folder printed pages are saved in, as a PDF.
    Pdf,
    /// The folder the library is backed up to.
    Backup,
    /// The folder a web gallery's own folder is made in.
    Gallery,
    /// A folder from elsewhere to add to the library.
    AddFolder,
}

pub(crate) type Looks = Vec<(ContentHash, VisualHash)>;

#[derive(Debug)]
pub enum Msg {
    Run(Tool),
    Picked(Purpose, PathBuf),
    Format(Format),
    Corner(Corner),
    Track(Result<Track, String>),
    ApplyTrack,
    Picasa(Box<PicasaImport>),
    Looks(Result<Looks, String>),
    Places(Result<Gazetteer, String>),
    /// Work of this kind finished, with what to tell the user.
    Finished(Kind, String),
    /// Why what was found could not be kept for next time.
    Unkept(String),
    WantDetails(usize),
    Details(Box<super::Details>),
}

impl Library {
    pub(super) fn tool(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Run(tool) => self.run(tool),
            Msg::Picked(Purpose::MoveTo, folder) => {
                self.no_command(|library| library.ask_move(&folder))
            }
            Msg::Picked(purpose, folder) => self.picked(purpose, folder),
            Msg::Format(format) => self.no_command(|library| library.format = format),
            Msg::Corner(corner) => self.no_command(|library| library.corner = corner),
            Msg::Track(track) => self.no_command(|library| library.took_track(track)),
            Msg::ApplyTrack => self.apply_track(),
            Msg::WantDetails(at) => self.want_details(at),
            answer => self.answered(answer),
        }
    }

    /// Takes in what background work found. The answer of work since
    /// abandoned for another library is dropped.
    fn answered(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Picasa(import) if self.tasks.is_running(Kind::Picasa) => self.took_picasa(&import),
            Msg::Looks(found) if self.tasks.is_running(Kind::LookAlikes) => {
                self.took_looks(found);
                self.read_pictures().into_iter().collect()
            }
            Msg::Places(found) => self.no_command(|library| library.took_places(found)),
            Msg::Finished(kind, notice) => {
                self.no_command(|library| library.finish_job(kind, notice))
            }
            Msg::Unkept(why) => self.no_command(|library| library.tell_unkept(&why)),
            Msg::Details(found) => self.no_command(|library| library.took_details(*found)),
            _ => Vec::new(),
        }
    }

    pub(super) fn no_command(&mut self, change: impl FnOnce(&mut Self)) -> Vec<Cmd> {
        change(self);
        Vec::new()
    }

    fn run(&mut self, tool: Tool) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        if let Some(why) = tool.kind().and_then(|kind| self.tasks.why_not(kind)) {
            self.notice = Some(why);
            return Vec::new();
        }
        match tool {
            Tool::Export | Tool::ContactSheet | Tool::Gallery | Tool::Geotag => vec![picker(tool)],
            Tool::Upload => self.start_upload(root),
            Tool::Picasa => self.start(Kind::Picasa, 0, Cmd::ReadPicasa { root }),
            Tool::LookAlikes => self.find_look_alikes(root),
            Tool::NamePlaces => self.start(Kind::Places, 0, Cmd::Places),
            Tool::ShowInFolder => self.reveal(&root, true),
            Tool::OpenFile => self.reveal(&root, false),
        }
    }

    /// Opens the photo in view, or the folder it is in, in the system's
    /// own app.
    fn reveal(&self, root: &std::path::Path, folder: bool) -> Vec<Cmd> {
        let current = self.current().and_then(|at| self.catalog.get(at));
        let Some(path) = current.map(|entry| entry.path().to_owned()) else { return Vec::new() };
        let path = if folder { path.parent().map(PathBuf::from).unwrap_or(path) } else { path };
        vec![Cmd::OpenPath(root.join(path))]
    }

    /// Starts background work and asks for it, unless work of its kind,
    /// or work in its way, is under way; then says why not.
    pub(crate) fn start(&mut self, kind: Kind, total: usize, command: Cmd) -> Vec<Cmd> {
        if let Some(why) = self.tasks.why_not(kind) {
            self.notice = Some(why);
            return Vec::new();
        }
        self.tasks.start(kind, total);
        vec![command]
    }

    /// Adds to what was said of the work that it will be done again.
    fn tell_unkept(&mut self, why: &str) {
        let said = self.notice.take().map(|said| said + " ").unwrap_or_default();
        let unkept = format!("It could not be kept for next time, so it will be done again: {why}");
        self.notice = Some(said + &unkept);
    }

    fn finish_job(&mut self, kind: Kind, notice: String) {
        self.tasks.finish(kind);
        self.notice = Some(notice);
    }

    /// The chosen photos in the order shown, or every shown photo.
    pub(super) fn batch(&self) -> Vec<usize> {
        let chosen = self.targets();
        if chosen.len() > 1 {
            self.shown.iter().copied().filter(|at| chosen.contains(at)).collect()
        } else {
            self.shown.clone()
        }
    }

    fn picked(&mut self, purpose: Purpose, folder: PathBuf) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let batch = self.batch();
        match purpose {
            Purpose::Export => {
                let items = self.export_items(&batch);
                let options = self.export_options(folder);
                self.start(Kind::Export, items.len(), Cmd::Export { root, items, options })
            }
            Purpose::ContactSheet => {
                let (items, again) = (self.sheet_items(&batch), None);
                self.start(Kind::Sheet, items.len(), Cmd::Sheet { root, items, folder, again })
            }
            Purpose::Pdf => self.make_pages(super::print::Destination::Folder(folder)),
            Purpose::Backup => self.back_up_to(folder),
            Purpose::Gallery => self.make_gallery(root, folder, &batch),
            Purpose::AddFolder => self.add_folder(folder),
            Purpose::MoveTo => Vec::new(),
        }
    }

    fn took_picasa(&mut self, import: &PicasaImport) -> Vec<Cmd> {
        self.tasks.finish(Kind::Picasa);
        let mut changed = Vec::new();
        for (path, edits) in &import.edits {
            let Some(at) = self.catalog.find(path) else { continue };
            for edit in edits {
                changed.extend(self.catalog.apply(&[at], edit));
            }
        }
        let albums = self.catalog.albums.clone();
        for (name, members) in &import.albums {
            self.catalog.albums.add(name, members.iter().map(PathBuf::as_path));
        }
        let photos: std::collections::BTreeSet<usize> = changed.iter().map(|(at, _)| *at).collect();
        self.notice = Some(picasa_notice(import, photos.len()));
        let shares = self.unshare_since(&albums);
        self.remember(Step { metas: changed, ..Step::albums(albums, shares) })
    }

    fn find_look_alikes(&mut self, root: PathBuf) -> Vec<Cmd> {
        let entries = self.catalog.entries().iter();
        let photos: Vec<_> = entries
            .filter(|e| e.facts.kind == MediaKind::Photo && e.facts.visual.is_none())
            .map(|e| (e.path().to_path_buf(), e.facts.content))
            .collect();
        if photos.is_empty() {
            self.show_look_alikes();
            return Vec::new();
        }
        self.start(Kind::LookAlikes, photos.len(), Cmd::Analyse { root, photos })
    }

    /// Shows the copies and look-alikes; not in the middle of finding
    /// everything, which is to leave the screen alone.
    fn show_look_alikes(&mut self) -> bool {
        let asked = self.lined_up.is_empty();
        if asked {
            self.collection = Collection::Duplicates;
            self.reselect();
        }
        asked
    }

    fn look_alikes_found(&self) -> String {
        let found = format!("{} photos are copies or look-alikes.", self.shown.len());
        if self.points.is_empty() {
            format!("{found} Learn to search by description to find scenes shot twice too.")
        } else {
            found
        }
    }

    fn took_looks(&mut self, found: Result<Looks, String>) {
        self.tasks.finish(Kind::LookAlikes);
        match found {
            Ok(found) => {
                let map: HashMap<_, _> = found.into_iter().collect();
                self.catalog.learn_looks(&map);
                if self.show_look_alikes() {
                    self.notice = Some(self.look_alikes_found());
                }
            }
            Err(why) => self.notice = Some(why),
        }
    }

    fn took_places(&mut self, found: Result<Gazetteer, String>) {
        self.tasks.finish(Kind::Places);
        match found {
            Ok(gazetteer) => {
                self.catalog.name_places(&gazetteer);
                self.gazetteer = Some(gazetteer);
                self.recount();
                self.notice = Some(format!("Named {} countries.", self.overview.countries.len()));
            }
            Err(why) => self.notice = Some(format!("Could not get place names: {why}")),
        }
    }
}

/// What a tool that first asks for a folder or a track asks with; the
/// track is the last of them.
const fn picker(tool: Tool) -> Cmd {
    match tool {
        Tool::Export => Cmd::PickFolder(Purpose::Export),
        Tool::ContactSheet => Cmd::PickFolder(Purpose::ContactSheet),
        Tool::Gallery => Cmd::PickFolder(Purpose::Gallery),
        _ => Cmd::PickGpx,
    }
}

fn picasa_notice(import: &PicasaImport, changed: usize) -> String {
    format!(
        "Read {} Picasa folders: {changed} photos updated, {} albums.",
        import.folders,
        import.albums.len()
    )
}

#[cfg(test)]
mod tests;
