//! Long work done in the background, all shown, counted and stopped alike.
//!
//! Each kind of work runs at most once at a time, beside other kinds unless
//! they would get in each other's way: moving files waits for anything that
//! reads them, and they wait for it.

/// The kinds of background work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Open,
    Save,
    Thumbnails,
    Export,
    Sheet,
    LookAlikes,
    Places,
    Picasa,
    Faces,
    Things,
    Writing,
    Judging,
    Learn,
    Print,
    Collage,
    Merge,
    Stitch,
    Split,
    Slideshow,
    Grow,
    Organise,
    Compare,
    Import,
    Drive,
    Phone,
    Backup,
    Restore,
    Gallery,
    Upload,
    Family,
    Trim,
}

impl Kind {
    /// What the status line calls the work while it runs.
    #[must_use]
    pub const fn name(self) -> &'static str {
        if self.keeps_the_library() {
            self.keeping_name()
        } else if self.looks_at_photos() {
            self.looking_name()
        } else if self.makes_from_photos() {
            self.making_name()
        } else {
            self.sharing_name()
        }
    }

    /// Whether the work reads, saves, brings in, backs up or restores the
    /// library.
    const fn keeps_the_library(self) -> bool {
        matches!(
            self,
            Self::Open
                | Self::Save
                | Self::Thumbnails
                | Self::Organise
                | Self::Compare
                | Self::Import
                | Self::Drive
                | Self::Phone
                | Self::Backup
                | Self::Restore
        )
    }

    /// Whether the work looks at the photos to learn about them.
    const fn looks_at_photos(self) -> bool {
        matches!(
            self,
            Self::LookAlikes
                | Self::Places
                | Self::Picasa
                | Self::Faces
                | Self::Things
                | Self::Writing
                | Self::Judging
                | Self::Learn
        )
    }

    /// The names of work that reads, saves and brings in the library;
    /// restoring from a backup is the last of them.
    const fn keeping_name(self) -> &'static str {
        match self {
            Self::Open => "Reading the library",
            Self::Save => "Saving changes",
            Self::Thumbnails => "Making thumbnails",
            Self::Organise => "Moving files",
            Self::Compare => "Comparing with the library",
            Self::Import => "Importing",
            Self::Drive => "Downloading from Google Drive",
            Self::Phone => "Copying from a phone or camera",
            Self::Backup => "Backing up the library",
            _ => "Restoring from a backup",
        }
    }

    /// The names of work that looks at the photos; learning to search by
    /// description is the last of them.
    const fn looking_name(self) -> &'static str {
        match self {
            Self::LookAlikes => "Comparing how photos look",
            Self::Places => "Getting place names",
            Self::Picasa => "Reading Picasa files",
            Self::Faces => "Looking for faces",
            Self::Things => "Looking at what photos show",
            Self::Writing => "Reading the text in photos",
            Self::Judging => "Looking for blurry photos and shut eyes",
            _ => "Looking at photos to search by description",
        }
    }

    /// The names of work that makes something new of the photos; a web
    /// gallery is the last of them.
    const fn making_name(self) -> &'static str {
        match self {
            Self::Export => "Exporting",
            Self::Sheet => "Making contact sheets",
            Self::Print => "Making pages",
            Self::Collage => "Making a collage",
            Self::Merge => "Merging exposures",
            Self::Stitch => "Stitching a panorama",
            Self::Split => "Finding prints on scans",
            Self::Slideshow => "Making a slideshow video",
            Self::Grow => "Making a growing-up video",
            _ => "Making a web gallery",
        }
    }

    /// The names of work that trims a video or shares photos; shared
    /// albums are the last of them.
    const fn sharing_name(self) -> &'static str {
        match self {
            Self::Trim => "Trimming a video",
            Self::Upload => "Uploading to Google Drive",
            _ => "Updating shared albums",
        }
    }

    /// Whether the work can be stopped part way. Saving and moving files
    /// always finish, so that sidecars and files agree.
    #[must_use]
    pub const fn stoppable(self) -> bool {
        !matches!(self, Self::Save | Self::Organise | Self::Places)
    }

    /// Whether the work reads the library's photos by where they are.
    const fn reads_files(self) -> bool {
        self.makes_from_photos()
            || matches!(
                self,
                Self::Open
                    | Self::LookAlikes
                    | Self::Picasa
                    | Self::Faces
                    | Self::Things
                    | Self::Writing
                    | Self::Judging
                    | Self::Learn
                    | Self::Backup
                    | Self::Restore
                    | Self::Upload
                    | Self::Family
                    | Self::Trim
            )
    }

    /// Whether the work makes something new of the library's photos.
    const fn makes_from_photos(self) -> bool {
        matches!(
            self,
            Self::Export
                | Self::Sheet
                | Self::Print
                | Self::Collage
                | Self::Merge
                | Self::Stitch
                | Self::Split
                | Self::Slideshow
                | Self::Grow
                | Self::Gallery
        )
    }

    /// Whether the two must not run at once.
    const fn clashes_with(self, other: Self) -> bool {
        matches!((self, other), (Self::Organise, o) if o.reads_files())
            || matches!((self, other), (s, Self::Organise) if s.reads_files())
            || matches!(
                (self, other),
                (Self::Backup, Self::Restore) | (Self::Restore, Self::Backup)
            )
    }

    /// Whether the work's answer only makes sense for the library it was
    /// asked of, so another library stops it. Exports, sheets, pages and
    /// collages are written from their own list and are let finish.
    const fn of_the_library(self) -> bool {
        matches!(
            self,
            Self::Open
                | Self::Thumbnails
                | Self::LookAlikes
                | Self::Picasa
                | Self::Faces
                | Self::Things
                | Self::Writing
                | Self::Judging
                | Self::Learn
                | Self::Family
        )
    }

    /// Whether the work is over once its count is reached, with no answer
    /// of its own to wait for.
    const fn ends_when_counted(self) -> bool {
        matches!(self, Self::Save | Self::Thumbnails)
    }
}

/// One piece of work under way: how many of how many are done, where a
/// total of zero means it cannot say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub kind: Kind,
    pub name: &'static str,
    pub done: usize,
    pub total: usize,
    /// Asked to stop, and finishing what it was doing.
    pub stopping: bool,
}

/// The work under way, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tasks {
    running: Vec<Task>,
}

/// What the status line and the background work say about tasks.
#[derive(Clone, Copy, Debug)]
pub enum Msg {
    Progress(Kind, usize, usize),
    Stop(Kind),
    Dismiss,
}

impl Tasks {
    /// Whether work of this kind may start now.
    #[must_use]
    pub fn can_start(&self, kind: Kind) -> bool {
        self.why_not(kind).is_none()
    }

    /// Why work of this kind may not start now, if it may not.
    #[must_use]
    pub fn why_not(&self, kind: Kind) -> Option<String> {
        let same = self.get(kind).map(|task| format!("{} is already under way.", task.name));
        same.or_else(|| self.clash(kind))
    }

    /// What other work is in the way of this kind, if any.
    #[must_use]
    pub fn clash(&self, kind: Kind) -> Option<String> {
        let other = self.running.iter().find(|task| task.kind.clashes_with(kind));
        other.map(|task| format!("{} has to finish first.", task.name))
    }

    /// Starts work under its usual name; false when it may not start.
    pub fn start(&mut self, kind: Kind, total: usize) -> bool {
        self.start_named(kind, kind.name(), total)
    }

    /// Starts work under a name of its own; false when it may not start.
    pub fn start_named(&mut self, kind: Kind, name: &'static str, total: usize) -> bool {
        let free = self.can_start(kind);
        if free {
            self.running.push(Task { kind, name, done: 0, total, stopping: false });
        }
        free
    }

    /// How far the work has got; work that ends when counted ends here.
    pub fn progress(&mut self, kind: Kind, done: usize, total: usize) {
        if let Some(task) = self.get_mut(kind) {
            (task.done, task.total) = (done, total);
        } else if kind.ends_when_counted() && done < total {
            self.running.push(Task { kind, name: kind.name(), done, total, stopping: false });
        }
        if kind.ends_when_counted() && done >= total {
            self.finish(kind);
        }
    }

    /// More of the same work, started if it was not under way.
    pub fn add(&mut self, kind: Kind, more: usize) {
        if more == 0 {
            return;
        }
        match self.get_mut(kind) {
            Some(task) => task.total += more,
            None => self.running.push(Task {
                kind,
                name: kind.name(),
                done: 0,
                total: more,
                stopping: false,
            }),
        }
    }

    /// Some of the work done; it ends when all is.
    pub fn advance(&mut self, kind: Kind, by: usize) {
        if let Some(task) = self.get_mut(kind) {
            let (done, total) = (task.done + by, task.total);
            self.progress(kind, done, total);
        }
    }

    /// Notes that the work was asked to stop.
    pub fn stopping(&mut self, kind: Kind) {
        if let Some(task) = self.get_mut(kind) {
            task.stopping = true;
        }
    }

    /// Drops the work whose answer only the library it was asked of could
    /// use, giving the kinds to stop.
    pub fn abandon_library_work(&mut self) -> Vec<Kind> {
        let (gone, kept) = std::mem::take(&mut self.running)
            .into_iter()
            .partition::<Vec<_>, _>(|task| task.kind.of_the_library());
        self.running = kept;
        gone.into_iter().map(|task| task.kind).collect()
    }

    pub fn finish(&mut self, kind: Kind) {
        self.running.retain(|task| task.kind != kind);
    }

    #[must_use]
    pub fn get(&self, kind: Kind) -> Option<&Task> {
        self.running.iter().find(|task| task.kind == kind)
    }

    fn get_mut(&mut self, kind: Kind) -> Option<&mut Task> {
        self.running.iter_mut().find(|task| task.kind == kind)
    }

    #[must_use]
    pub fn is_running(&self, kind: Kind) -> bool {
        self.get(kind).is_some()
    }

    #[must_use]
    pub fn running(&self) -> &[Task] {
        &self.running
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.running.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_kind_of_work_has_a_name_of_its_own() {
        let every = [
            Kind::Open,
            Kind::Save,
            Kind::Thumbnails,
            Kind::Export,
            Kind::Sheet,
            Kind::LookAlikes,
            Kind::Places,
            Kind::Picasa,
            Kind::Faces,
            Kind::Things,
            Kind::Writing,
            Kind::Judging,
            Kind::Learn,
            Kind::Print,
            Kind::Collage,
            Kind::Merge,
            Kind::Stitch,
            Kind::Split,
            Kind::Slideshow,
            Kind::Grow,
            Kind::Organise,
            Kind::Compare,
            Kind::Import,
            Kind::Drive,
            Kind::Phone,
            Kind::Backup,
            Kind::Restore,
            Kind::Gallery,
            Kind::Upload,
            Kind::Family,
            Kind::Trim,
        ];
        let names: HashSet<&str> = every.iter().map(|kind| kind.name()).collect();
        assert_eq!(names.len(), every.len(), "no two kinds share a name");
        assert_eq!(Kind::Backup.name(), "Backing up the library");
        assert_eq!(Kind::Family.name(), "Updating shared albums");
    }

    #[test]
    fn different_work_runs_side_by_side_but_each_kind_once() {
        let mut tasks = Tasks::default();
        assert!(tasks.start(Kind::Export, 10));
        assert!(!tasks.start(Kind::Export, 5), "one export at a time");
        assert!(tasks.start_named(Kind::Faces, "Faces", 0));
        assert_eq!(tasks.running().len(), 2);
        assert_eq!(tasks.get(Kind::Faces).map(|t| t.name), Some("Faces"));
        tasks.progress(Kind::Export, 4, 10);
        assert_eq!(tasks.get(Kind::Export).map(|t| (t.done, t.total)), Some((4, 10)));
        tasks.progress(Kind::Export, 10, 10);
        assert!(tasks.is_running(Kind::Export), "an export ends with its answer");
        tasks.finish(Kind::Export);
        tasks.finish(Kind::Faces);
        assert!(tasks.is_empty());
    }

    #[test]
    fn moving_files_waits_for_whatever_reads_them() {
        let mut tasks = Tasks::default();
        assert!(tasks.start(Kind::Export, 1));
        assert!(!tasks.can_start(Kind::Organise));
        assert_eq!(
            tasks.why_not(Kind::Organise).as_deref(),
            Some("Exporting has to finish first.")
        );
        assert_eq!(tasks.why_not(Kind::Export).as_deref(), Some("Exporting is already under way."));
        assert!(tasks.start(Kind::Thumbnails, 1), "thumbnails do not mind");
        tasks.finish(Kind::Export);
        assert!(tasks.start(Kind::Organise, 0));
        assert!(!tasks.can_start(Kind::Print) && tasks.can_start(Kind::Drive));
        assert!(!Kind::Organise.stoppable() && Kind::Print.stoppable());
    }

    #[test]
    fn counted_work_starts_and_ends_by_its_count() {
        let mut tasks = Tasks::default();
        tasks.add(Kind::Save, 0);
        assert!(tasks.is_empty());
        tasks.add(Kind::Save, 2);
        tasks.add(Kind::Save, 1);
        tasks.advance(Kind::Save, 2);
        assert_eq!(tasks.get(Kind::Save).map(|t| (t.done, t.total)), Some((2, 3)));
        tasks.advance(Kind::Save, 1);
        assert!(!tasks.is_running(Kind::Save));
        tasks.advance(Kind::Save, 1);
        tasks.progress(Kind::Thumbnails, 0, 0);
        assert!(tasks.is_empty(), "nothing to make, so nothing shown");
        tasks.progress(Kind::Thumbnails, 1, 4);
        tasks.stopping(Kind::Thumbnails);
        assert_eq!(tasks.get(Kind::Thumbnails).map(|t| t.stopping), Some(true));
        tasks.progress(Kind::Thumbnails, 4, 4);
        assert!(tasks.is_empty());
        tasks.progress(Kind::Export, 1, 2);
        assert!(tasks.is_empty(), "an export is started, not counted into being");
    }

    #[test]
    fn another_library_drops_the_work_only_this_one_could_use() {
        let mut tasks = Tasks::default();
        for kind in [Kind::Faces, Kind::Export, Kind::Save, Kind::Thumbnails] {
            assert!(tasks.start(kind, 1));
        }
        assert_eq!(tasks.abandon_library_work(), [Kind::Faces, Kind::Thumbnails]);
        let kept: Vec<_> = tasks.running().iter().map(|task| task.kind).collect();
        assert_eq!(kept, [Kind::Export, Kind::Save]);
    }
}
