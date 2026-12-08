//! Making pages to print: drawn on a worker thread, saved as a PDF, and
//! opened in the system's PDF viewer or left in the folder the user chose.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sin_engine::Cancel;
use sin_library::print::{self, Printed};

use super::super::system::try_open;
use super::super::{Post, cache_folder};
use crate::app::library::print::{Destination, Msg, Pages};
use crate::app::library::tools;

/// Pages made for printing are kept this long, for the PDF viewer to read.
const KEPT: Duration = Duration::from_hours(24);

pub(super) fn print(pages: &Pages, cancel: &Cancel, post: &Post) {
    let folder = match &pages.to {
        Destination::Folder(folder) => Some(folder.clone()),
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

/// Draws the pages and saves them in `folder`, after clearing out old
/// pages made only for printing.
pub(super) fn make(
    pages: &Pages,
    folder: &Path,
    cancel: &Cancel,
    post: &Post,
) -> Result<(PathBuf, Printed), String> {
    let total = pages.items.len();
    let report = |done| post.send(tools::Msg::Progress(done, total));
    let printed = print::render(&pages.root, &pages.items, pages.options, cancel, &report)?;
    if pages.to == Destination::Printer {
        tidy(folder, KEPT);
    }
    let path = print::save(&printed.pdf, folder, "Photos.pdf")
        .map_err(|error| format!("{}: {error}", folder.display()))?;
    Ok((path, printed))
}

/// What to tell the user once the pages are made.
pub(super) fn told(printed: &Printed, path: &Path, to: &Destination) -> String {
    let pages = plural(printed.pages, "page");
    let done = match to {
        Destination::Printer => format!("Opened {pages} in your PDF viewer to print."),
        Destination::Folder(_) => format!("Saved {pages} as {}.", path.display()),
    };
    let missing = printed.missing;
    let missing =
        (missing > 0).then(|| format!(" {} could not be read.", plural(missing, "photo")));
    format!("{done}{}", missing.unwrap_or_default())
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
    use std::time::SystemTime;

    use image::{Rgb, RgbImage};
    use sin_catalog::{Develop, Rotation};
    use sin_core::ContentHash;
    use sin_library::print::PrintOptions;
    use sin_library::sheet::SheetItem;

    use super::*;
    use crate::shell::tests::{post, wait_for};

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
        let told = wait_for(&inbox, |msg| match msg {
            crate::app::Msg::Library(crate::app::library::Msg::Print(Msg::Printed(told))) => {
                Some(told)
            }
            _ => None,
        });
        let saved = out.path().join("Photos.pdf");
        let expected = format!("Saved 2 pages as {}. 1 photo could not be read.", saved.display());
        assert_eq!(told, Ok(expected));
        assert!(fs::read(saved).expect("pdf").starts_with(b"%PDF-"));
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
            let then = SystemTime::now() - Duration::from_secs(age);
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
