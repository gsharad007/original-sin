//! Batch tools: export, contact sheets, GPX geotagging, Picasa import,
//! look-alike detection and naming places.

use std::collections::HashMap;
use std::path::PathBuf;

use sin_catalog::gpx::{Clock, Track};
use sin_catalog::places::Gazetteer;
use sin_catalog::{Collection, Edit, naming};
use sin_core::{ContentHash, MediaKind, VisualHash};
use sin_library::PicasaImport;
use sin_library::export::{ExportItem, ExportOptions, Format};
use sin_library::sheet::SheetItem;
use sin_library::watermark::{Corner, Watermark};

use super::history::Step;
use super::{Cmd, Library};
use crate::app::tasks::Kind;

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

pub type Looks = Vec<(ContentHash, VisualHash)>;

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
                self.no_command(|library| library.took_looks(found))
            }
            Msg::Places(found) => self.no_command(|library| library.took_places(found)),
            Msg::Finished(kind, notice) => {
                self.no_command(|library| library.finish_job(kind, notice))
            }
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
            Tool::Export => vec![Cmd::PickFolder(Purpose::Export)],
            Tool::ContactSheet => vec![Cmd::PickFolder(Purpose::ContactSheet)],
            Tool::Gallery => vec![Cmd::PickFolder(Purpose::Gallery)],
            Tool::Upload => self.start_upload(root),
            Tool::Geotag => vec![Cmd::PickGpx],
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
                let items = self.sheet_items(&batch);
                self.start(Kind::Sheet, items.len(), Cmd::Sheet { root, items, folder })
            }
            Purpose::Pdf => self.make_pages(super::print::Destination::Folder(folder)),
            Purpose::Backup => self.back_up_to(folder),
            Purpose::Gallery => self.make_gallery(root, folder, &batch),
            Purpose::AddFolder => self.add_folder(folder),
            Purpose::MoveTo => Vec::new(),
        }
    }

    pub(super) fn export_options(&self, folder: PathBuf) -> ExportOptions {
        let side = self.drafts.side.trim().parse().ok().filter(|&side| side > 0);
        ExportOptions {
            folder,
            longest_side: side,
            format: self.format,
            watermark: self.watermark(),
        }
    }

    /// The watermark typed in the export settings, if any.
    pub(super) fn watermark(&self) -> Option<Watermark> {
        let text = self.drafts.watermark.trim();
        (!text.is_empty()).then(|| Watermark { text: text.to_owned(), corner: self.corner })
    }

    pub(super) fn export_items(&self, batch: &[usize]) -> Vec<ExportItem> {
        let template =
            Some(self.drafts.template.trim()).filter(|t| !t.is_empty()).unwrap_or("{name}");
        let entries = batch.iter().filter_map(|&at| self.catalog.get(at));
        let photos = entries.filter(|e| self.format == Format::Original || !e.is_video());
        photos
            .enumerate()
            .map(|(sequence, entry)| {
                let extension = self.format.extension(entry.path());
                self.export_item(entry, naming::file_name(template, entry, sequence + 1, extension))
            })
            .collect()
    }

    /// A copy of the photo to make, under this name.
    pub(super) fn export_item(&self, entry: &sin_catalog::Entry, file_name: String) -> ExportItem {
        ExportItem {
            relative: entry.path().to_path_buf(),
            rotation: entry.meta.rotation,
            develop: entry.meta.develop.clone(),
            file_name,
            xmp: self.copy_xmp(entry),
        }
    }

    pub(super) fn sheet_items(&self, batch: &[usize]) -> Vec<SheetItem> {
        let entries = batch.iter().filter_map(|&at| self.catalog.get(at)).filter(|e| !e.is_video());
        entries
            .map(|e| SheetItem {
                relative: e.path().to_path_buf(),
                content: e.facts.content,
                rotation: e.meta.rotation,
                develop: e.meta.develop.clone(),
            })
            .collect()
    }

    fn took_track(&mut self, track: Result<Track, String>) {
        match track {
            Ok(track) if !track.is_empty() => {
                self.notice = Some(format!(
                    "Loaded a track of {} points. Choose photos and press Geotag.",
                    track.points().len()
                ));
                self.track = Some(track);
            }
            Ok(_) => self.notice = Some("That file holds no timed track points.".into()),
            Err(why) => self.notice = Some(format!("Could not read the track: {why}")),
        }
    }

    /// Places each chosen photo where the track was when it was taken.
    fn apply_track(&mut self) -> Vec<Cmd> {
        let Some(track) = self.track.clone() else { return Vec::new() };
        let hours: f64 = self.drafts.clock.trim().replace(',', ".").parse().unwrap_or(0.0);
        let seconds = (hours * 3600.0).round();
        let clock = Clock { ahead_of_utc: seconds_as_i64(seconds), ..Clock::default() };
        let (mut changed, mut placed) = (Vec::new(), 0);
        for at in self.batch() {
            let place = self
                .catalog
                .get(at)
                .and_then(sin_catalog::Entry::local)
                .and_then(|t| track.locate(t, clock));
            if let Some(place) = place {
                let stack = self.with_partners(vec![at], false);
                let moved = self.catalog.apply(&stack, &Edit::Place(Some(place)));
                placed += usize::from(moved.iter().any(|(changed, _)| *changed == at));
                changed.extend(moved);
            }
        }
        self.notice = Some(format!("Placed {placed} photos from the track."));
        self.remember(Step::metas(changed))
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
        self.remember(Step { metas: changed, albums: Some(albums), guesses: Vec::new() })
    }

    fn find_look_alikes(&mut self, root: PathBuf) -> Vec<Cmd> {
        let entries = self.catalog.entries().iter();
        let photos: Vec<_> = entries
            .filter(|e| e.facts.kind == MediaKind::Photo && e.facts.visual.is_none())
            .map(|e| (e.path().to_path_buf(), e.facts.content))
            .collect();
        if photos.is_empty() {
            self.collection = Collection::Duplicates;
            self.reselect();
            return Vec::new();
        }
        self.start(Kind::LookAlikes, photos.len(), Cmd::Analyse { root, photos })
    }

    fn took_looks(&mut self, found: Result<Looks, String>) {
        self.tasks.finish(Kind::LookAlikes);
        match found {
            Ok(found) => {
                let map: HashMap<_, _> = found.into_iter().collect();
                self.catalog.learn_looks(&map);
                self.collection = Collection::Duplicates;
                self.reselect();
                let found = format!("{} photos are copies or look-alikes.", self.shown.len());
                self.notice = Some(if self.points.is_empty() {
                    format!("{found} Learn to search by description to find scenes shot twice too.")
                } else {
                    found
                });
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

#[expect(clippy::cast_possible_truncation, reason = "clamped to a day either way first")]
const fn seconds_as_i64(seconds: f64) -> i64 {
    seconds.clamp(-86_400.0, 86_400.0) as i64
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
