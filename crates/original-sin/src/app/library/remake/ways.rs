//! From what a file says of how it was made to the work that makes it
//! again: the recorded settings and edits, and the originals where they
//! are now.

use std::path::{Path, PathBuf};

use sin_output::export::{Effort, ExportItem, ExportOptions};
use sin_output::made::Source;
use sin_output::print::{self, PrintOptions};
use sin_output::record;
use sin_output::sheet::{self, SheetItem};
use sin_stitch::collage::{self, CollageOptions};
use sin_stitch::prints::Print;
use sin_stitch::{merge, panorama};
use sin_video::grow::{self, GrowOptions, Grown};
use sin_video::slideshow::{self, SlideshowOptions};
use sin_video::trim;

use super::name_of;
use super::plan::{Again, Here, Plan};
use crate::app::library::merge::{Merging, source};
use crate::app::library::print::{Destination, Pages};
use crate::app::library::prints::Splitting;
use crate::app::library::slideshow::Showing;
use crate::app::library::stitch::Stitching;
use crate::app::library::video::{Trimming, tenths};
use crate::app::library::{Cmd, collage as collages, growing};
use crate::app::tasks::Kind;

/// What a file says it is, and how it is made again if all that is known
/// of it makes sense.
type Way<T> = (&'static str, fn(&T) -> Option<Plan>);

impl Again<'_> {
    /// Every kind of file but prints, whose words end in a number.
    const WAYS: [Way<Self>; 9] = [
        (record::WHAT, Self::copy),
        (sheet::WHAT, Self::sheet),
        (print::WHAT, Self::pages),
        (collage::WHAT, Self::collage),
        (merge::WHAT, Self::merged),
        (panorama::WHAT, Self::stitched),
        (slideshow::WHAT, Self::slideshow),
        (grow::WHAT, Self::growing),
        (trim::WHAT, Self::trimmed),
    ];

    /// The work that makes the file again; none if it was made in a way
    /// this version does not know.
    pub(super) fn plan(&self) -> Option<Plan> {
        let way = Self::WAYS.iter().find(|(what, _)| *what == self.told.making.what);
        way.map_or_else(|| self.print(), |(_, way)| way(self))
    }

    fn items(&self) -> Vec<SheetItem> {
        let item = |&(one, entry): &Here<'_>| SheetItem {
            relative: entry.path().to_path_buf(),
            content: one.content,
            rotation: one.rotation,
            develop: one.develop.clone(),
        };
        self.from.iter().map(item).collect()
    }

    /// The originals as others are made from them unedited; what is made
    /// says what it said before.
    fn sources(&self) -> Vec<Source> {
        let as_then = |&(one, entry): &Here<'_>| {
            let mut now = source(entry);
            now.rotation = one.rotation;
            now.origin.xmp.clone_from(&self.told.said);
            now
        };
        self.from.iter().map(as_then).collect()
    }

    fn root(&self) -> PathBuf {
        self.root.to_path_buf()
    }

    /// The folder the file is in.
    fn folder(&self) -> PathBuf {
        self.file.parent().unwrap_or(self.root).to_path_buf()
    }

    /// The work, done in as many steps, whose result goes beside the file.
    fn here(&self, (kind, total): (Kind, usize), command: Cmd) -> Plan {
        Plan { kind, total, command, place: self.folder().display().to_string() }
    }

    /// The work, whose result goes beside the first of the originals.
    fn beside(&self, (kind, total): (Kind, usize), command: Cmd) -> Option<Plan> {
        let (_, first) = self.from.first()?;
        Some(Plan { kind, total, command, place: format!("Beside {}", first.path().display()) })
    }

    fn copy(&self) -> Option<Plan> {
        let (format, longest_side, watermark) = record::how(&self.told.making)?;
        let item = self.items().into_iter().next()?;
        let SheetItem { relative, rotation, develop, .. } = item;
        let (file_name, xmp) = (name_of(self.file), self.told.said.clone());
        let items = vec![ExportItem { relative, rotation, develop, file_name, xmp }];
        let options = ExportOptions {
            folder: self.folder(),
            longest_side,
            format,
            watermark,
            effort: Effort::default(),
        };
        Some(self.here((Kind::Export, 1), Cmd::Export { root: self.root(), items, options }))
    }

    fn sheet(&self) -> Option<Plan> {
        let layout = sheet::Layout::from_making(&self.told.making)?;
        let (items, again) = (self.items(), Some((name_of(self.file), layout)));
        let work = (Kind::Sheet, items.len());
        let (root, folder) = (self.root(), self.folder());
        Some(self.here(work, Cmd::Sheet { root, items, folder, again }))
    }

    fn pages(&self) -> Option<Plan> {
        let options = PrintOptions::from_making(&self.told.making)?;
        let (items, to) = (self.items(), Destination::Beside(self.file.to_path_buf()));
        let work = (Kind::Print, items.len());
        Some(self.here(work, Cmd::Print(Pages { root: self.root(), items, options, to })))
    }

    fn collage(&self) -> Option<Plan> {
        let options = CollageOptions::from_making(&self.told.making)?;
        let items = self.items();
        let (kind, total, root) = (Kind::Collage, items.len(), self.root());
        let command = Cmd::Collage(collages::Making { root, items, options });
        Some(Plan { kind, total, command, place: in_library(collage::FOLDER) })
    }

    fn merged(&self) -> Option<Plan> {
        let (root, items) = (self.root(), self.sources());
        let fits = (merge::FEWEST..=merge::MOST).contains(&items.len());
        let work = (Kind::Merge, 2 * items.len());
        self.beside(work, Cmd::Merge(Merging { root, items })).filter(|_| fits)
    }

    fn stitched(&self) -> Option<Plan> {
        let (root, items) = (self.root(), self.sources());
        let fits = (panorama::FEWEST..=panorama::MOST).contains(&items.len());
        let work = (Kind::Stitch, 2 * items.len());
        self.beside(work, Cmd::Stitch(Stitching { root, items })).filter(|_| fits)
    }

    fn print(&self) -> Option<Plan> {
        let print = Some(Print::from_making(&self.told.making)?);
        let splitting = Splitting { root: self.root(), items: self.sources(), print };
        self.beside((Kind::Split, 1), Cmd::Split(splitting))
    }

    /// The work of a video made of photos, once it has its music.
    fn video(&self, (kind, steps): (Kind, usize), command: Cmd) -> Plan {
        let total = steps + usize::from(self.music.is_some());
        Plan { kind, total, command, place: in_library(slideshow::FOLDER) }
    }

    fn slideshow(&self) -> Option<Plan> {
        let (options, items) = (SlideshowOptions::from_making(&self.told.making)?, self.items());
        let options = SlideshowOptions { music: self.music.map(Path::to_path_buf), ..options };
        let (steps, showing) = (items.len(), Showing { root: self.root(), items, options });
        Some(self.video((Kind::Slideshow, steps), Cmd::Slideshow(showing)))
    }

    fn growing(&self) -> Option<Plan> {
        let options = GrowOptions::from_making(&self.told.making)?;
        let said = self.items().into_iter().zip(&self.from);
        let photos = said.map(|(item, (one, _))| Grown::from_original(item, one));
        let photos: Vec<Grown> = photos.collect::<Option<_>>()?;
        let steps = grow::steps(photos.len(), options.pace);
        let (person, music) = (grow::whose(self.file), self.music.map(Path::to_path_buf));
        let making = growing::Making { root: self.root(), person, photos, options, music };
        Some(self.video((Kind::Grow, steps), Cmd::Grow(Box::new(making))))
    }

    fn trimmed(&self) -> Option<Plan> {
        let (span, cut) = trim::from_making(&self.told.making)?;
        let (one, entry) = self.from.first()?;
        let (path, content) = (entry.path().to_path_buf(), one.content);
        let trimming = Trimming { root: self.root(), path, content, span, cut };
        self.beside((Kind::Trim, tenths(span.1 - span.0)), Cmd::Trim(trimming))
    }
}

fn in_library(folder: &str) -> String {
    format!("{folder}, in the library")
}
