//! Opening a library folder and taking in what the background work found.

use std::path::PathBuf;

use sin_catalog::places::Gazetteer;
use sin_catalog::{Catalog, Held, Meta, Overview};
use sin_engine::Progress;
use sin_library::Opened;

use super::folders::Large;
use super::things::Words;
use super::{Cmd, Library, Making, Status, reread};
use crate::app::tasks::Kind;

/// Why a library is not open once the user stopped reading it.
pub(crate) const STOPPED: &str = "stopped";

#[derive(Debug, Default)]
pub struct Found {
    pub opened: Opened,
    /// Whether every file was read again, as the user asked.
    pub again: bool,
    pub gazetteer: Option<Gazetteer>,
    /// The faces found in earlier searches, from the cache.
    pub faces: sin_sight::faces::Faces,
    /// What earlier runs found photos show, from the cache.
    pub things: sin_sight::things::Things,
    /// The words earlier runs read in photos, from the cache.
    pub writing: sin_sight::writing::Writing,
    /// What earlier runs judged of photos, from the cache.
    pub qualities: sin_sight::quality::Qualities,
    /// Where photos looked at in earlier runs sit, from the cache.
    pub points: sin_sight::points::Points,
    /// The copies a sync service kept of files two computers changed at
    /// once, merged before reading.
    pub merged: sin_library::conflicts::Merged,
    /// The albums shared with family.
    pub shares: sin_catalog::Shares,
    /// What the sidebar counts, once [`Self::readied`].
    pub overview: Option<Overview>,
}

impl Found {
    /// Has the catalog know the towns its photos were taken in and what was
    /// found in them, and counts them: on the thread that read the library,
    /// for in a large one this takes longer than the window may wait.
    #[must_use]
    pub(crate) fn readied(mut self) -> Self {
        let catalog = &mut self.opened.catalog;
        self.gazetteer.iter().for_each(|gazetteer| catalog.name_places(gazetteer));
        let words = Words { things: &self.things, points: &self.points, faces: &self.faces };
        catalog.see(|content| words.of(content));
        catalog.read(|content| self.writing.words(content));
        catalog.judge(|content| self.qualities.get(content));
        self.counted()
    }

    fn counted(mut self) -> Self {
        self.overview = Some(self.opened.catalog.overview());
        self.opened.catalog.copies();
        self
    }

    /// Counts the photos again of which this was said before, and names
    /// their places.
    pub(super) fn recounted(mut self, before: &[(usize, Held<Meta>)]) -> Self {
        let catalog = &mut self.opened.catalog;
        if let Some(gazetteer) = &self.gazetteer {
            catalog.name_places_of(before.iter().map(|(at, _)| *at), gazetteer);
        }
        self.overview.iter_mut().for_each(|overview| catalog.recount(overview, before));
        self
    }
}

#[derive(Debug)]
pub enum Msg {
    Open(PathBuf),
    Reload,
    /// Read every file of the library again, changed or not.
    Rehash,
    Progress(Progress),
    /// What reading the library in this folder found.
    Done(PathBuf, Box<Result<Found, String>>),
    /// What the thumbnail cache holds, once trimmed.
    Cache(sin_imaging::thumbs::Usage),
    /// What the screen-size copies of photos in added folders take.
    Large(sin_imaging::thumbs::Usage),
    /// A new limit for the thumbnail cache, in bytes.
    CacheLimit(u64),
    /// Keep screen-size copies of photos in added folders, or no longer.
    KeepLarge(bool),
    /// The graphics card found to draw edits.
    Card(String),
}

impl Library {
    pub(super) fn load(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Open(root) => self.open(root),
            Msg::Reload => self.root.clone().map(|root| self.open(root)).unwrap_or_default(),
            Msg::Rehash => self.root.clone().map(|root| self.read(root, true)).unwrap_or_default(),
            Msg::Progress(progress) => {
                self.tasks.progress(Kind::Open, progress.done, progress.total);
                Vec::new()
            }
            Msg::Done(root, found) if self.root.as_ref() == Some(&root) => self.finish(*found),
            Msg::Done(..) => Vec::new(),
            Msg::CacheLimit(limit) => {
                self.thumb_limit = limit;
                self.thumbnails_ahead().into_iter().collect()
            }
            Msg::KeepLarge(on) => {
                self.large = Large { on, ..Large::default() };
                self.thumbnails_ahead().into_iter().collect()
            }
            found => self.note(found),
        }
    }

    /// Takes in what was found out about this computer.
    fn note(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Cache(usage) => self.thumb_usage = Some(usage),
            Msg::Large(usage) => self.large.usage = usage,
            Msg::Card(name) => self.card = Some(name),
            _ => {}
        }
        Vec::new()
    }

    /// Opens a library, or reads the open one again while it stays on
    /// screen.
    pub(super) fn open(&mut self, root: PathBuf) -> Vec<Cmd> {
        self.read(root, false)
    }

    /// Reads a library, and if asked every file of it `again`, to find any
    /// that changed without its time showing it.
    fn read(&mut self, root: PathBuf, again: bool) -> Vec<Cmd> {
        let same = self.root.as_ref() == Some(&root);
        if same && self.tasks.is_running(Kind::Open) {
            return Vec::new();
        }
        if let Some(why) = self.tasks.clash(Kind::Open) {
            self.notice = Some(why);
            return Vec::new();
        }
        let mut commands = if same { Vec::new() } else { self.leave() };
        self.root = Some(root.clone());
        if !self.is_open() {
            self.status = Status::Opening;
        }
        self.changed.clear();
        self.tasks.start(Kind::Open, 0);
        commands.push(Cmd::Open { root, again });
        commands
    }

    fn finish(&mut self, found: Result<Found, String>) -> Vec<Cmd> {
        self.tasks.finish(Kind::Open);
        match found {
            Ok(found) => {
                let said = reread::told(&found);
                let commands = self.take_in(found);
                self.notice = said.or_else(|| self.notice.take());
                commands
            }
            Err(why) if self.is_open() => {
                self.arriving = None;
                self.notice = Some(format!("Could not read the library again: {why}"));
                Vec::new()
            }
            Err(why) => {
                self.status = Status::Failed(why);
                Vec::new()
            }
        }
    }

    /// Shows what was read, with what was changed meanwhile; what was said
    /// before stays unless something could not be read.
    fn take_in(&mut self, found: Found) -> Vec<Cmd> {
        let found = self.with_changes(found);
        self.shares = found.shares;
        self.things = found.things;
        self.writing = found.writing;
        self.qualities = found.qualities;
        self.points = found.points;
        self.by_description &= !self.points.is_empty();
        self.faces.index = found.faces;
        self.gazetteer = found.gazetteer.or_else(|| self.gazetteer.take());
        let opened = found.opened;
        let disks = self.disks_told(&opened.folders);
        self.folders = opened.folders;
        let overview = found.overview.unwrap_or_else(|| opened.catalog.overview());
        self.show_read(opened.catalog, overview);
        self.tell_opened(opened.unreadable.len(), &found.merged);
        self.notice = disks.or_else(|| self.notice.take());
        self.work_ahead()
    }

    /// What is begun in the background once photos were read.
    fn work_ahead(&mut self) -> Vec<Cmd> {
        let mut commands = self.regroup();
        commands.extend(self.thumbnails_ahead());
        commands.extend(self.watch());
        commands.extend(self.read_pictures());
        commands.extend(self.picked_up_late());
        commands
    }

    /// Says what came or went, or what could not be read, unless copies
    /// were merged, which is said first.
    fn tell_opened(&mut self, unreadable: usize, merged: &sin_library::conflicts::Merged) {
        if let Some(before) = self.arriving.take() {
            self.arrived(before);
        } else if unreadable > 0 {
            self.notice = Some(format!("{unreadable} files could not be read and are not shown."));
        }
        self.notice = merged_told(merged).or_else(|| self.notice.take());
    }

    /// Every photo, those shown first, so their thumbnails are made ahead.
    fn thumbnails_ahead(&self) -> Option<Cmd> {
        let root = self.root.clone()?;
        let entries = self.catalog.entries();
        let mut listed = vec![false; entries.len()];
        let photos = self
            .shown
            .iter()
            .copied()
            .chain(0..entries.len())
            .filter(|&at| listed.get_mut(at).is_some_and(|seen| !std::mem::replace(seen, true)))
            .filter_map(|at| entries.get(at))
            .filter(|entry| !entry.is_copy())
            .map(|entry| entry.facts.clone())
            .collect();
        let (limit, large) = (self.thumb_limit, self.large.on);
        Some(Cmd::MakeThumbnails(Making { root, photos, limit, large }))
    }

    /// Takes a freshly opened catalog, keeping what the user was looking at.
    pub(super) fn show_read(&mut self, mut catalog: Catalog, overview: Overview) {
        catalog.set_likeness(self.alikes.likeness);
        let chosen = self.chosen();
        self.keep_steps(&catalog);
        let viewing = self.viewing();
        self.sorting = self.sorting_in(&catalog);
        std::mem::replace(&mut self.catalog, catalog).let_go();
        self.overview = overview;
        self.status = Status::Open;
        // WHY: the dialog holds places in the catalog, which a new catalog moves
        self.growing.close();
        let was_viewing = viewing.is_some();
        self.view_again(viewing);
        self.sort_again(was_viewing);
        self.choose_again(&chosen);
        self.pick_again();
        self.reselect();
    }
}

/// What to say of the copies merged, if there were any.
fn merged_told(merged: &sin_library::conflicts::Merged) -> Option<String> {
    let files = merged.files.len();
    let said = (files > 0).then(|| {
        let files = if files == 1 { "1 file".to_owned() } else { format!("{files} files") };
        format!(
            "Merged {files} that two computers changed at once; the copies the sync service \
                kept are in the bin."
        )
    });
    match (said, merged.failed.first()) {
        (said, None) => said,
        (said, Some(first)) => Some(format!(
            "{}Could not merge {} of the copies a sync service kept, the first: {first}",
            said.map(|said| said + " ").unwrap_or_default(),
            merged.failed.len()
        )),
    }
}

#[cfg(test)]
mod tests {

    use sin_catalog::Develop;
    use sin_engine::Phase;

    use super::*;
    use crate::app::library::testing::{self, entry, library};

    fn found(names: &[&str]) -> Box<Result<Found, String>> {
        found_in(names.iter().map(|n| entry(n, "2024:01:01 00:00:00")).collect())
    }

    fn found_in(entries: Vec<sin_catalog::Entry>) -> Box<Result<Found, String>> {
        Box::new(Ok(testing::found(entries, vec![])))
    }

    #[test]
    fn opening_shows_progress_then_the_photos() {
        let mut library = Library::default();
        assert_eq!(
            library.load(Msg::Open("/lib".into())),
            [Cmd::Open { root: "/lib".into(), again: false }]
        );
        assert_eq!(library.load(Msg::Open("/lib".into())), Vec::<Cmd>::new());
        let progress = Progress { phase: Phase::Listing, done: 2, total: 5 };
        drop(library.load(Msg::Progress(progress)));
        assert_eq!(library.status, Status::Opening);
        let open = library.tasks.get(Kind::Open).map(|task| (task.done, task.total));
        assert_eq!(open, Some((2, 5)));
        drop(library.load(Msg::Done("/lib".into(), found(&["a.jpg", "b.jpg"]))));
        assert!(library.is_open());
        assert_eq!(library.shown.len(), 2);
        drop(library.load(Msg::Progress(progress)));
        assert!(library.is_open());
    }

    #[test]
    fn thumbnails_are_made_ahead_for_every_photo_those_shown_first() {
        let mut library = Library::default();
        drop(library.load(Msg::Open("/lib".into())));
        let entries =
            vec![entry("old.jpg", "2020:01:01 00:00:00"), entry("new.jpg", "2024:01:01 00:00:00")];
        let commands = library.load(Msg::Done("/lib".into(), found_in(entries)));
        let asked = commands.iter().find_map(|command| match command {
            Cmd::MakeThumbnails(making) => Some((making.root.clone(), making.photos.clone())),
            _ => None,
        });
        let (root, photos) = asked.expect("thumbnails asked for");
        assert_eq!(root, std::path::Path::new("/lib"));
        let names: Vec<_> = photos.iter().map(|photo| photo.path.to_string_lossy()).collect();
        assert_eq!(names, ["new.jpg", "old.jpg"], "in the order shown, newest first");
    }

    #[test]
    fn a_new_cache_limit_trims_and_plans_again() {
        let mut library = library(&["a.jpg"]);
        let usage = sin_imaging::thumbs::Usage { files: 3, bytes: 900 };
        assert_eq!(library.load(Msg::Cache(usage)), Vec::<Cmd>::new());
        assert_eq!(library.thumb_usage, Some(usage));
        let commands = library.load(Msg::CacheLimit(1 << 30));
        assert_eq!(library.thumb_limit, 1 << 30);
        assert!(
            matches!(commands.as_slice(), [Cmd::MakeThumbnails(making)] if making.limit == 1 << 30)
        );
    }

    #[test]
    fn a_failure_is_shown_and_reload_tries_again() {
        let mut library = Library::default();
        assert_eq!(library.load(Msg::Reload), Vec::<Cmd>::new());
        drop(library.load(Msg::Open("/lib".into())));
        drop(library.load(Msg::Done("/lib".into(), Box::new(Err("gone".into())))));
        assert_eq!(library.status, Status::Failed("gone".into()));
        assert_eq!(library.load(Msg::Reload), [Cmd::Open { root: "/lib".into(), again: false }]);
    }

    #[test]
    fn every_file_is_read_again_when_asked_and_what_came_of_it_is_said() {
        let mut library = library(&["a.jpg"]);
        assert_eq!(Library::default().load(Msg::Rehash), []);
        assert_eq!(library.load(Msg::Rehash), [Cmd::Open { root: "/lib".into(), again: true }]);
        assert_eq!(library.load(Msg::Rehash), [], "one is under way");
        let mut read = testing::found(vec![entry("a.jpg", "")], vec![]);
        read.again = true;
        drop(library.load(Msg::Done("/lib".into(), Box::new(Ok(read)))));
        let said = "Read 0 files again. All hold what they held before.";
        assert_eq!(library.notice.as_deref(), Some(said));
        library.notice = None;
        drop(library.load(Msg::Reload));
        drop(library.load(Msg::Done("/lib".into(), found(&["a.jpg"]))));
        assert_eq!(library.notice, None, "nobody asked");
    }

    #[test]
    fn reading_again_keeps_the_photos_on_show_and_what_was_said() {
        let mut library = library(&["a.jpg"]);
        library.notice = Some("Imported 1 file.".into());
        assert_eq!(library.load(Msg::Reload), [Cmd::Open { root: "/lib".into(), again: false }]);
        assert!(library.is_open() && library.tasks.is_running(Kind::Open));
        drop(library.load(Msg::Done("/lib".into(), found(&["a.jpg", "b.jpg"]))));
        assert_eq!((library.shown.len(), library.notice.as_deref()), (2, Some("Imported 1 file.")));
        drop(library.load(Msg::Reload));
        drop(library.load(Msg::Done("/lib".into(), Box::new(Err("gone".into())))));
        assert_eq!(library.notice.as_deref(), Some("Could not read the library again: gone"));
        assert!(library.is_open() && library.tasks.is_empty());
    }

    #[test]
    fn another_library_stops_the_work_of_the_last() {
        let mut library = library(&["a.jpg"]);
        drop(library.load(Msg::Reload));
        library.tasks.start(Kind::Faces, 1);
        library.tasks.start(Kind::Export, 1);
        let commands = library.load(Msg::Open("/other".into()));
        let open = Cmd::Open { root: "/other".into(), again: false };
        assert_eq!(commands, [Cmd::Stop(Kind::Open), Cmd::Stop(Kind::Faces), open]);
        drop(library.load(Msg::Done("/lib".into(), found(&["old.jpg"]))));
        assert!(!library.is_open(), "the last library's photos are not taken");
        assert!(library.tasks.is_running(Kind::Export), "an export is let finish");
    }

    #[test]
    fn no_other_library_opens_while_files_move() {
        let mut library = library(&["a.jpg"]);
        library.tasks.start(Kind::Organise, 0);
        assert_eq!(library.load(Msg::Open("/other".into())), Vec::<Cmd>::new());
        let moving = Some("Moving files has to finish first.");
        assert_eq!((library.catalog.len(), library.notice.as_deref()), (1, moving));
    }

    #[test]
    fn another_library_starts_afresh() {
        let mut library = library(&["a.jpg"]);
        library.query = "x".into();
        library.thumb_limit = 1 << 30;
        library.by_description = true;
        let warm = sin_catalog::develop::Preset { name: "Warm".into(), look: Develop::default() };
        library.retouch.presets = vec![warm.clone()];
        assert_eq!(library.load(Msg::Card("A card".into())), Vec::<Cmd>::new());
        drop(library.load(Msg::Open("/other".into())));
        assert!(library.query.is_empty() && library.catalog.is_empty());
        assert_eq!(library.thumb_limit, 1 << 30, "a setting, kept");
        assert_eq!(library.retouch.presets, [warm], "so are the presets");
        assert!(library.by_description, "so is Describe, until a library has no points");
        drop(library.load(Msg::Done("/other".into(), found(&["b.jpg"]))));
        assert!(!library.by_description, "this one was never looked at");
        assert_eq!(library.card.as_deref(), Some("A card"), "the same card draws");
    }

    #[test]
    fn merged_copies_are_told_with_what_could_not_be_merged() {
        use sin_library::conflicts::Merged;
        assert_eq!(merged_told(&Merged::default()), None);
        let one = Merged { files: vec!["a.jpg.xmp".into()], failed: vec![] };
        let said = merged_told(&one).expect("told");
        assert!(said.starts_with("Merged 1 file that two computers changed at once"), "{said}");
        let both = Merged { files: vec!["a".into(), "b".into()], failed: vec!["c: busy".into()] };
        let said = merged_told(&both).expect("told");
        assert!(said.starts_with("Merged 2 files"), "{said}");
        assert!(
            said.ends_with(
                "Could not merge 1 of the copies a sync service kept, the first: c: busy"
            )
        );
    }

    #[test]
    fn opening_tells_of_merged_copies() {
        let one =
            sin_library::conflicts::Merged { files: vec!["a.jpg.xmp".into()], failed: vec![] };
        let mut library = Library::default();
        drop(library.load(Msg::Open("/lib".into())));
        let mut found = found(&["a.jpg"]);
        if let Ok(found) = found.as_mut() {
            found.merged = one;
        }
        drop(library.load(Msg::Done("/lib".into(), found)));
        assert!(
            library.notice.as_deref().is_some_and(|notice| notice.starts_with("Merged 1 file"))
        );
    }
}
