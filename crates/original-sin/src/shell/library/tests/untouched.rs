//! The rule every tool keeps: an original is never changed, and whatever
//! is made of it says how, well enough to make it again.

use std::time::SystemTime;

use sin_catalog::develop::Crop;
use sin_catalog::xmp::making_in;
use sin_output::made::{Origin, Source};
use sin_output::print::PrintOptions;
use sin_stitch::collage::CollageOptions;

use super::*;
use crate::app::library::print::{Destination, Pages};
use crate::app::library::{collage, growing, merge, print, prints, slideshow, stitch, video};

/// The library's two photos, and all that is known of each on the disk.
struct Originals {
    root: tempfile::TempDir,
    before: Vec<(Vec<u8>, SystemTime)>,
}

const NAMES: [&str; 2] = ["a.png", "b.png"];

fn on_disk(root: &Path) -> Vec<(Vec<u8>, SystemTime)> {
    let read = |name: &&str| {
        let path = root.join(name);
        let changed = std::fs::metadata(&path).and_then(|found| found.modified()).expect("time");
        (std::fs::read(path).expect("photo"), changed)
    };
    NAMES.iter().map(read).collect()
}

fn originals() -> Originals {
    let root = tempfile::tempdir().expect("temp");
    for name in NAMES {
        photo(root.path(), name);
    }
    let before = on_disk(root.path());
    Originals { root, before }
}

pub(super) fn edits() -> (Rotation, Develop) {
    let crop = Crop::new(0.0, 0.0, 0.5, 1.0);
    (Rotation::quarter_turns(1), Develop { crop, exposure: 20, ..Develop::default() })
}

impl Originals {
    fn content(&self, at: usize) -> ContentHash {
        sin_engine::hash_of(&self.before[at].0)
    }

    /// The photos with their edits, as pages, sheets and collages take them.
    fn items(&self) -> Vec<SheetItem> {
        let item = |(at, name): (usize, &&str)| {
            let (relative, (rotation, develop)) = (name.into(), edits());
            SheetItem { relative, content: self.content(at), rotation, develop }
        };
        NAMES.iter().enumerate().map(item).collect()
    }

    fn sources(&self) -> Vec<Source> {
        let source = |(at, name): (usize, &&str)| {
            let origin = Origin { relative: name.into(), ..Origin::default() };
            Source { content: self.content(at), rotation: Rotation::default(), origin }
        };
        NAMES.iter().enumerate().map(source).collect()
    }
}

fn exporting(root: &Path, folder: &Path) -> Cmd {
    let item = |name: &&str| {
        let (rotation, develop) = edits();
        let (relative, file_name) = (name.into(), format!("{name}.jpg"));
        ExportItem { relative, rotation, develop, file_name, xmp: None }
    };
    let (folder, format) = (folder.into(), Format::Jpeg { quality: 80 });
    let options = ExportOptions {
        folder,
        longest_side: Some(16),
        format,
        watermark: None,
        effort: sin_output::export::Effort::default(),
    };
    Cmd::Export { root: root.into(), items: NAMES.iter().map(item).collect(), options }
}

/// Runs the command to its end.
pub(super) fn done(cmd: Cmd) {
    let (post, inbox) = post();
    run_here(cmd, post);
    let ended = |msg| match msg {
        Library::Tool(tools::Msg::Finished(_, _)) => Some(Ok(())),
        Library::Print(print::Msg::Printed(made)) => Some(made.map(drop)),
        Library::Collage(collage::Msg::Made(_, made))
        | Library::Merge(merge::Msg::Merged(_, made))
        | Library::Stitch(stitch::Msg::Stitched(_, made)) => Some(made.map(drop)),
        Library::Slideshow(slideshow::Msg::Made(made))
        | Library::Growing(growing::Msg::Made(made))
        | Library::Video(video::Msg::Trimmed(made)) => Some(made.map(drop)),
        Library::Prints(prints::Msg::Split(split)) => {
            Some(split.scans.into_iter().try_for_each(|scanned| scanned.prints.map(drop)))
        }
        _ => None,
    };
    assert_eq!(hear(&inbox, ended), Ok(()));
}

/// Every file below the folder but the originals and the sidecars.
pub(super) fn made_below(folder: &Path) -> Vec<PathBuf> {
    let listing = std::fs::read_dir(folder).expect("folder").flatten().map(|entry| entry.path());
    let (folders, files): (Vec<_>, Vec<_>) = listing.partition(|path| path.is_dir());
    let is_made = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        !NAMES.contains(&&*name) && !name.ends_with(".xmp")
    };
    let deeper = folders.iter().flat_map(|folder| made_below(folder));
    files.into_iter().filter(is_made).chain(deeper).collect()
}

#[test]
fn originals_stay_as_they_were_and_what_is_made_of_them_says_how() {
    let (originals, out) = (originals(), tempfile::tempdir().expect("temp"));
    let (root, folder) = (originals.root.path(), out.path());
    let (rotation, develop) = edits();
    let meta = Meta { rotation, develop, caption: Some("Tide".into()), ..Meta::default() };
    let edited = NAMES.map(|name| (name.into(), 0, meta.clone().into()));
    assert!(save(Save::Meta(root.into(), edited.into(), None)).is_ok());
    let items = originals.items();
    done(exporting(root, folder));
    done(Cmd::Sheet {
        root: root.into(),
        items: items.clone(),
        folder: folder.into(),
        again: None,
    });
    let to = Destination::Folder(folder.into());
    let pages = Pages { root: root.into(), items, options: PrintOptions::default(), to };
    done(Cmd::Print(pages));
    let (items, options) = (originals.items(), CollageOptions::default());
    done(Cmd::Collage(collage::Making { root: root.into(), items, options }));
    done(Cmd::Merge(merge::Merging { root: root.into(), items: originals.sources() }));
    assert_eq!(on_disk(root), originals.before);
    let made = [made_below(root), made_below(folder)].concat();
    assert_eq!(made.len(), 6, "two copies, a sheet, pages, a collage and a merge: {made:?}");
    for path in made {
        let making = making_in(&std::fs::read(&path).expect("read")).expect("how it was made");
        assert!(!making.originals.is_empty() && !making.settings.is_empty(), "{path:?}");
        for original in making.originals {
            let at = NAMES.iter().position(|name| *name == original.name).expect("one of them");
            assert_eq!(original.content, originals.content(at));
            let edited = (original.rotation, original.develop) == edits();
            assert_eq!(edited, making.what != "HDR", "{path:?}: a merge is of the photos unedited");
        }
    }
}
