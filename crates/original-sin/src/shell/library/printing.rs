//! Making pages to print, drawn on a worker thread, saved as a PDF, and
//! opened in the system's PDF viewer or left in the folder the user chose;
//! and making collages, merged exposures and panoramas, and splitting
//! scans of prints, saved in the library.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sin_engine::Cancel;
use sin_output::made;
use sin_output::print::{self, Printed};
use sin_stitch::{collage, merge, panorama, prints};

use super::super::system::try_open;
use super::super::{Post, cache_folder};
use crate::app::library::collage::{Making, Msg as collage_msg};
use crate::app::library::merge::{Merging, Msg as merge_msg};
use crate::app::library::print::{Destination, Msg, Pages};
use crate::app::library::prints::{Msg as prints_msg, Scanned, Split, Splitting};
use crate::app::library::remake::name_of;
use crate::app::library::stitch::{Msg as stitch_msg, Stitching};
use crate::app::tasks::{self, Kind};

const LOST: &str = "The photo the result was made from is no longer in the list.";

/// Pages made for printing are kept this long, for the PDF viewer to read.
const KEPT: Duration = Duration::from_hours(24);

pub(super) fn print(pages: &Pages, cancel: &Cancel, post: &Post) {
    let folder = match &pages.to {
        Destination::Folder(folder) => Some(folder.clone()),
        Destination::Beside(file) => file.parent().map(Path::to_path_buf),
        Destination::Printer => cache_folder().map(|cache| cache.join("print")),
    };
    let folder = folder.ok_or_else(|| "There is no folder to put the pages in.".to_owned());
    let made = folder.and_then(|folder| make(pages, &folder, cancel, post));
    let told = made.and_then(|(path, printed)| {
        if pages.to == Destination::Printer {
            try_open(&path).map_err(|error| {
                format!(
                    "The pages are in {}, but they could not be opened ({error}).",
                    path.display()
                )
            })?;
        }
        Ok(told(&printed, &path, &pages.to))
    });
    post.send(Msg::Printed(told));
}

/// Draws the collage and saves it in the library as a new photo.
pub(super) fn collage(making: &Making, cancel: &Cancel, post: &Post) {
    let total = making.items.len();
    let report = post.done_of(Kind::Collage, total);
    let made = collage::render(&making.root, &making.items, making.options, cancel, &report);
    let saved = made.and_then(|drawn| {
        collage::save(&making.root, &drawn).map_err(|error| format!("{}: {error}", collage::FOLDER))
    });
    post.send(collage_msg::Made(making.root.clone(), Box::new(saved)));
}

/// Merges the exposures and saves the result beside the photo the others
/// were lined up with.
pub(super) fn merge(merging: &Merging, cancel: &Cancel, post: &Post) {
    let total = 2 * merging.items.len();
    let report = post.done_of(Kind::Merge, total);
    let merged = merge::merge(&merging.root, &merging.items, cancel, &report);
    let saved = merged.and_then(|merged| {
        let item = merging.items.get(merged.reference).ok_or_else(|| LOST.to_owned())?;
        let origin = &item.origin;
        let making = merged.making(&merging.items);
        made::save(&merging.root, &merged.picture, origin, &making, made::Format::Tiff)
            .map_err(|error| format!("{}: {error}", origin.relative.display()))
    });
    post.send(merge_msg::Merged(merging.root.clone(), Box::new(saved)));
}

/// Splits each scan into its prints, one scan after another, until all
/// are done or the work is stopped, and tells what each gave.
pub(super) fn split(splitting: &Splitting, cancel: &Cancel, post: &Post) {
    let total = splitting.items.len();
    let mut scanned = Vec::with_capacity(total);
    for item in &splitting.items {
        if cancel.is_requested() {
            break;
        }
        let prints = match &splitting.print {
            Some((number, print)) => {
                prints::again(&splitting.root, item, (*number, print)).map(|made| vec![made])
            }
            None => prints::split(&splitting.root, item),
        };
        scanned.push(Scanned { scan: item.origin.relative.clone(), prints });
        post.send(tasks::Msg::Progress(Kind::Split, scanned.len(), total));
    }
    let root = splitting.root.clone();
    post.send(prints_msg::Split(Box::new(Split { root, scans: scanned })));
}

/// Stitches the panorama and saves it beside the photo the others were
/// placed against.
pub(super) fn stitch(stitching: &Stitching, cancel: &Cancel, post: &Post) {
    let total = 2 * stitching.items.len();
    let report = post.done_of(Kind::Stitch, total);
    let stitched = panorama::stitch(&stitching.root, &stitching.items, cancel, &report);
    let saved = stitched.and_then(|stitched| {
        let item = stitching.items.get(stitched.reference).ok_or_else(|| LOST.to_owned())?;
        let origin = &item.origin;
        let making = stitched.making(&stitching.items);
        made::save(&stitching.root, &stitched.picture, origin, &making, made::Format::Jpeg)
            .map_err(|error| format!("{}: {error}", origin.relative.display()))
    });
    post.send(stitch_msg::Stitched(stitching.root.clone(), Box::new(saved)));
}

/// Draws the pages and saves them in `folder`, after clearing out old
/// pages made only for printing.
pub(super) fn make(
    pages: &Pages,
    folder: &Path,
    cancel: &Cancel,
    post: &Post,
) -> Result<(PathBuf, Printed), String> {
    let total = pages.items.len();
    let report = post.done_of(Kind::Print, total);
    let printed = print::render(&pages.root, &pages.items, pages.options, cancel, &report)?;
    if pages.to == Destination::Printer {
        tidy(folder, KEPT);
    }
    let name = match &pages.to {
        Destination::Beside(file) => name_of(file),
        _ => "Photos.pdf".to_owned(),
    };
    let path = print::save(&printed.pdf, folder, &name)
        .map_err(|error| format!("{}: {error}", folder.display()))?;
    Ok((path, printed))
}

/// What to tell the user once the pages are made.
pub(super) fn told(printed: &Printed, path: &Path, to: &Destination) -> String {
    let pages = plural(printed.pages, "page");
    let done = match to {
        Destination::Printer => format!("Opened {pages} in your PDF viewer to print."),
        _ => format!("Saved {pages} as {}.", path.display()),
    };
    match printed.missing {
        0 => done,
        missing => format!("{done} {} could not be read.", plural(missing, "photo")),
    }
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// Removes PDFs older than `kept` from the app's own print folder.
pub(super) fn tidy(folder: &Path, kept: Duration) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let age = entry.metadata().and_then(|meta| meta.modified()).ok();
        let old = age.and_then(|at| at.elapsed().ok()).is_some_and(|age| age > kept);
        if old && path.extension().is_some_and(|extension| extension == "pdf") {
            drop(fs::remove_file(path));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use image::{Rgb, RgbImage};
    use sin_catalog::{Develop, Rotation};
    use sin_core::ContentHash;
    use sin_output::print::PrintOptions;
    use sin_output::sheet::SheetItem;

    use super::*;
    use crate::shell::tests::{Inbox, Library, hear, post};

    fn pages(root: &Path, to: Destination) -> Pages {
        let photo = RgbImage::from_pixel(60, 40, Rgb([20, 120, 220]));
        photo.save(root.join("a.png")).expect("photo");
        let item = |name: &str| SheetItem {
            relative: name.into(),
            content: ContentHash::from_bytes([1; 32]),
            rotation: Rotation::default(),
            develop: Develop::default(),
        };
        let items = vec![item("a.png"), item("gone.png")];
        Pages { root: root.into(), items, options: PrintOptions::default(), to }
    }

    #[test]
    fn pages_saved_in_a_folder_are_a_pdf_and_say_what_was_missing() {
        let (root, out) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
        let (post, inbox) = post();
        print(
            &pages(root.path(), Destination::Folder(out.path().into())),
            &Cancel::default(),
            &post,
        );
        let told = hear(&inbox, |msg| match msg {
            Library::Print(Msg::Printed(told)) => Some(told),
            _ => None,
        });
        let saved = out.path().join("Photos.pdf");
        let expected = format!("Saved 2 pages as {}. 1 photo could not be read.", saved.display());
        assert_eq!(told, Ok(expected));
        assert!(fs::read(saved).expect("pdf").starts_with(b"%PDF-"));
    }

    #[test]
    fn pages_made_again_go_beside_the_file_under_its_name() {
        let root = tempfile::tempdir().expect("temp");
        let earlier = root.path().join("Album.pdf");
        fs::write(&earlier, b"as it was").expect("write");
        let pages = pages(root.path(), Destination::Beside(earlier.clone()));
        let (path, _) = make(&pages, root.path(), &Cancel::default(), &post().0).expect("made");
        assert_eq!(path, root.path().join("Album (2).pdf"));
        assert_eq!(fs::read(earlier).expect("read"), b"as it was");
    }

    #[test]
    fn a_cancelled_print_saves_nothing() {
        let (root, out) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
        let cancel = Cancel::default();
        cancel.request();
        let (post, _inbox) = post();
        let pages = pages(root.path(), Destination::Printer);
        assert!(make(&pages, out.path(), &cancel, &post).is_err());
        assert_eq!(fs::read_dir(out.path()).expect("folder").count(), 0);
    }

    fn made(inbox: &Inbox) -> Result<sin_core::Facts, String> {
        hear(inbox, |msg| match msg {
            Library::Collage(collage_msg::Made(_, made)) => Some(*made),
            _ => None,
        })
    }

    #[test]
    fn a_collage_is_saved_in_the_library_as_a_new_photo() {
        let root = tempfile::tempdir().expect("temp");
        let Pages { items, .. } = pages(root.path(), Destination::Printer);
        let mut photos = items.clone();
        photos.push(items[0].clone());
        let making = Making {
            root: root.path().into(),
            items: photos,
            options: sin_stitch::collage::CollageOptions::default(),
        };
        let (sender, inbox) = post();
        collage(&making, &Cancel::default(), &sender);
        let facts = made(&inbox).expect("made");
        assert_eq!(facts.path, Path::new("Collages/Collage.jpg"));
        assert!(root.path().join(&facts.path).exists());
        let lost = Making { items: vec![items[1].clone()], ..making };
        let (sender, inbox) = post();
        collage(&lost, &Cancel::default(), &sender);
        assert_eq!(made(&inbox).err().as_deref(), Some("None of the photos could be read."));
    }

    #[test]
    fn printing_says_how_many_pages_it_opened() {
        let printed = Printed { pdf: Vec::new(), pages: 1, missing: 0 };
        let told = told(&printed, Path::new("p.pdf"), &Destination::Printer);
        assert_eq!(told, "Opened 1 page in your PDF viewer to print.");
    }

    #[test]
    fn only_old_pdfs_are_cleared_from_the_print_folder() {
        let folder = tempfile::tempdir().expect("temp");
        let made = |name: &str, age: u64| {
            let file = File::create(folder.path().join(name)).expect("file");
            let then = crate::shell::clock::now() - Duration::from_secs(age);
            file.set_modified(then).expect("age");
        };
        made("old.pdf", 3 * 86_400);
        made("new.pdf", 60);
        made("old.txt", 3 * 86_400);
        tidy(folder.path(), KEPT);
        tidy(&folder.path().join("missing"), KEPT);
        let mut left: Vec<_> = fs::read_dir(folder.path())
            .expect("folder")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["new.pdf", "old.txt"]);
    }
}
