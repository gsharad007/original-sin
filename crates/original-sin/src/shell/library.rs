//! Effects of the library browser: opening, saving sidecars and albums, and
//! the batch tools.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use sin_catalog::gpx::Track;
use sin_catalog::{Albums, Develop, Meta};
use sin_cloud::http::Transport;
use sin_engine::Cancel;
use sin_library::export::{ExportItem, ExportOptions};
use sin_library::sheet::{self, Layout, SheetItem};
use sin_library::{Looks, picture, write_meta};

use super::system::{open_path, pick_folder, pick_gpx};
use super::{Post, cache_folder, detach};
use crate::app::library::load::{self, Found};
use crate::app::library::tools::Purpose;
use crate::app::library::{Cmd, Details, edit, tools};

const SHEET_ROWS: usize = 6;

pub(super) fn run(command: Cmd, post: Post, cancel: Cancel, web: Arc<dyn Transport>) {
    match command {
        Cmd::Open { root } => detach(move || open(&root, &cancel, &post)),
        Cmd::PickFolder(purpose) => detach(move || pick(purpose, &post)),
        Cmd::PickGpx => detach(move || pick_track(&post)),
        Cmd::Export { root, items, options } => {
            detach(move || export(&root, &items, &options, &cancel, &post));
        }
        Cmd::Sheet { root, items, folder } => detach(move || sheets(&root, &items, &folder, &post)),
        Cmd::ReadPicasa { root } => detach(move || {
            let found = sin_library::read_picasa(&root, sin_library::default_contacts().as_deref());
            post.send(tools::Msg::Picasa(Box::new(found)));
        }),
        Cmd::Analyse { root, photos } => detach(move || analyse(&root, &photos, &cancel, &post)),
        Cmd::Details { root, path, content, develop } => {
            detach(move || details(&root, (path, develop), content, &post));
        }
        Cmd::Places => detach(move || places(web.as_ref(), &post)),
        Cmd::OpenPath(path) => detach(move || open_path(&path)),
        Cmd::Write { .. } | Cmd::SaveAlbums { .. } | Cmd::Cancel => {}
    }
}

fn open(root: &Path, cancel: &Cancel, post: &Post) {
    let cache = cache_folder();
    let report = |progress| post.send(load::Msg::Progress(progress));
    let found = sin_library::open(root, cache.as_deref(), cancel, &report)
        .map(|opened| Found {
            opened,
            gazetteer: cache.as_deref().and_then(sin_cloud::places::load),
        })
        .map_err(|_| "stopped".to_owned());
    post.send(load::Msg::Done(Box::new(found)));
}

fn read_track(file: &Path) -> Result<Track, String> {
    std::fs::read_to_string(file).map(|text| Track::parse_gpx(&text)).map_err(|e| e.to_string())
}

fn export(
    root: &Path,
    items: &[ExportItem],
    options: &ExportOptions,
    cancel: &Cancel,
    post: &Post,
) {
    let total = items.len();
    let report = |done| post.send(tools::Msg::Progress(done, total));
    let results = sin_library::export::export(root, items, options, cancel, &report);
    let saved = results.iter().filter(|r| r.is_ok()).count();
    let first_error = results
        .iter()
        .find_map(|r| r.as_ref().err())
        .map(|e| format!(" First problem: {e}"))
        .unwrap_or_default();
    post.send(tools::Msg::Finished(format!(
        "Exported {saved} of {total} to {}.{first_error}",
        options.folder.display()
    )));
}

fn sheets(root: &Path, items: &[SheetItem], folder: &Path, post: &Post) {
    let layout = Layout::default();
    let per_page = usize::try_from(layout.columns).unwrap_or(5) * SHEET_ROWS;
    let cache = cache_folder();
    let mut made = Vec::new();
    for (page, chunk) in items.chunks(per_page.max(1)).enumerate() {
        let image = sheet::compose(root, chunk, layout, cache.as_deref());
        made.push(sheet::save(&image, folder, &format!("contact-sheet-{:02}.jpg", page + 1)));
        post.send(tools::Msg::Progress((page + 1) * per_page, items.len()));
    }
    let saved = made.iter().filter(|r| r.is_ok()).count();
    post.send(tools::Msg::Finished(format!(
        "Saved {saved} contact sheets in {}.",
        folder.display()
    )));
}

fn analyse(root: &Path, photos: &[(PathBuf, sin_core::ContentHash)], cancel: &Cancel, post: &Post) {
    let cache = cache_folder();
    let report = |done, total| post.send(tools::Msg::Progress(done, total));
    let found = sin_library::analyse(root, photos, cache.as_deref(), cancel, &report);
    if let (Ok(found), Some(cache)) = (&found, &cache) {
        let mut known = Looks::load(cache);
        known.extend(found.iter().copied());
        drop(known.save(cache));
    }
    post.send(tools::Msg::Looks(found.map_err(|_| "Stopped comparing.".to_owned())));
}

/// Camera settings from the file and a histogram of its edited thumbnail.
fn details(
    root: &Path,
    (path, develop): (PathBuf, Develop),
    content: sin_core::ContentHash,
    post: &Post,
) {
    let fields = sin_library::details(root, &path);
    let cache = cache_folder();
    let thumbnail = picture::developed_thumbnail(root, &path, content, cache.as_deref(), &develop);
    let histogram = thumbnail.as_ref().map(picture::histogram);
    post.send(tools::Msg::Details(Box::new(Details { path, develop, fields, histogram })));
}

fn pick(purpose: Purpose, post: &Post) {
    if let Some(folder) = pick_folder() {
        post.send(tools::Msg::Picked(purpose, folder));
    }
}

fn pick_track(post: &Post) {
    if let Some(file) = pick_gpx() {
        post.send(tools::Msg::Track(read_track(&file)));
    }
}

fn places(web: &dyn Transport, post: &Post) {
    let found = cache_folder().map_or_else(
        || Err("there is no folder to keep them in".to_owned()),
        |cache| {
            sin_cloud::places::load(&cache).map_or_else(
                || sin_cloud::places::download(web, &cache).map_err(|e| e.to_string()),
                Ok,
            )
        },
    );
    post.send(tools::Msg::Places(found));
}

enum Write {
    Meta(PathBuf, Vec<(PathBuf, Meta)>),
    Albums(PathBuf, Albums),
}

/// Writes sidecars and albums one after another on a thread of its own,
/// so quick successive edits of one photo land in order.
pub(super) struct Writer {
    jobs: Sender<Write>,
}

impl Writer {
    pub(super) fn start(post: Post) -> Self {
        let (jobs, inbox) = channel::<Write>();
        detach(move || {
            for job in inbox {
                post.send(edit::Msg::Saved(save(job)));
            }
        });
        Self { jobs }
    }

    pub(super) fn write(&self, root: PathBuf, items: Vec<(PathBuf, Meta)>) {
        drop(self.jobs.send(Write::Meta(root, items)));
    }

    pub(super) fn albums(&self, root: PathBuf, albums: Albums) {
        drop(self.jobs.send(Write::Albums(root, albums)));
    }
}

fn save(job: Write) -> Result<usize, String> {
    match job {
        Write::Meta(root, items) => {
            for (relative, meta) in &items {
                write_meta(&root, relative, meta)
                    .map_err(|e| format!("{}: {e}", relative.display()))?;
            }
            Ok(items.len())
        }
        Write::Albums(root, albums) => {
            sin_library::save_albums(&root, &albums).map(|()| 0).map_err(|e| format!("albums: {e}"))
        }
    }
}

#[cfg(test)]
mod tests;
