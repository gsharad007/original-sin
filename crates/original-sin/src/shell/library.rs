//! Effects of the library browser: opening, saving sidecars and albums, and
//! the batch tools.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use sin_catalog::gpx::Track;
use sin_catalog::{Albums, Develop, Meta, Shares};
use sin_cloud::http::Transport;
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_faces::Recognizer;
use sin_library::export::{ExportItem, ExportOptions};
use sin_library::faces::Candidate;
use sin_library::organise::{self, Job};
use sin_library::quality::Qualities;
use sin_library::sheet::{self, Layout, SheetItem};
use sin_library::writing::Writing;
use sin_library::{Looks, picture, write_meta_of};
use sin_things::Namer;

use super::system::{open_path, pick_folder, pick_music, pick_profile, pick_tracks};
use super::{Post, cache_folder, detach};
use crate::app::library::faces::{self, Hunt, Search};
use crate::app::library::judging::Judging;
use crate::app::library::load::{self, Found};
use crate::app::library::tools::Purpose;
use crate::app::library::{
    Cmd, Details, backup, colours, edit, judging, organise as organising, retouch, things, tools,
};
use crate::app::tasks::{self, Kind};

const SHEET_ROWS: usize = 6;
/// The side of the copy a white balance is picked on, and how many of its
/// pixels either side of the point are averaged, to see past noise.
const SAMPLE_SIDE: u32 = 1024;
const SAMPLE_REACH: u32 = 3;

pub(super) fn run(command: Cmd, post: Post, cancel: Cancel, web: Arc<dyn Transport>) {
    match command {
        Cmd::Open { root } => detach(move || open(&root, &cancel, &post)),
        command if asks_the_system(&command) => system(command, post),
        Cmd::Export { root, items, options } => {
            detach(move || export(&root, &items, &options, &cancel, &post));
        }
        Cmd::Sheet { root, items, folder } => detach(move || sheets(&root, &items, &folder, &post)),
        Cmd::ReadPicasa { root } => detach(move || picasa(&root, &post)),
        Cmd::Analyse { root, photos } => detach(move || analyse(&root, &photos, &cancel, &post)),
        other => learn(other, post, cancel, web),
    }
}

/// Work that may first download what it needs: place names, or a model
/// to look at the photos with, each on a worker thread.
fn learn(command: Cmd, post: Post, cancel: Cancel, web: Arc<dyn Transport>) {
    match command {
        Cmd::Places => detach(move || places(web.as_ref(), &post)),
        Cmd::FindFaces(hunt) => detach(move || find_faces(hunt, (web.as_ref(), &cancel), &post)),
        Cmd::FindThings(hunt) => detach(move || find_things(hunt, (web.as_ref(), &cancel), &post)),
        Cmd::Look(look) => detach(move || describing::look(look, (web.as_ref(), &cancel), &post)),
        Cmd::ReadWriting(reading) => {
            detach(move || reading::read(reading, (web.as_ref(), &cancel), &post));
        }
        Cmd::Judge(judging) => detach(move || judge(judging, &cancel, &post)),
        Cmd::Upload(job) => detach(move || sharing::upload(*job, web.as_ref(), &cancel, &post)),
        Cmd::Family(job) => detach(move || family::update(*job, web.as_ref(), &cancel, &post)),
        other => make(other, cancel, post),
    }
}

/// Pages to print, collages, merged exposures, panoramas, backups and
/// galleries, each on a worker thread.
fn make(command: Cmd, cancel: Cancel, post: Post) {
    match command {
        Cmd::Print(pages) => detach(move || printing::print(&pages, &cancel, &post)),
        Cmd::Collage(making) => detach(move || printing::collage(&making, &cancel, &post)),
        Cmd::Merge(merging) => detach(move || printing::merge(&merging, &cancel, &post)),
        Cmd::Stitch(stitching) => detach(move || printing::stitch(&stitching, &cancel, &post)),
        Cmd::Split(splitting) => detach(move || printing::split(&splitting, &cancel, &post)),
        Cmd::Backup { root, to, deep } => detach(move || backup(root, to, deep, &cancel, &post)),
        Cmd::Gallery(making) => detach(move || sharing::gallery(&making, &cancel, &post)),
        other => photo_details(other, cancel, post),
    }
}

/// A photo's details, a colour sampled from it, faces grouped, red eyes
/// found and lens profiles looked up, each on a worker thread.
fn photo_details(command: Cmd, cancel: Cancel, post: Post) {
    match command {
        Cmd::Details { root, path, content, develop } => {
            detach(move || details(&root, (path, develop), content, &post));
        }
        Cmd::Sample { root, path, point } => detach(move || sample(&root, path, point, &post)),
        Cmd::GroupFaces(candidates) => detach(move || group_faces(&candidates, &post)),
        Cmd::FindRedEyes { root, path, turns } => {
            detach(move || red_eyes(&root, path, turns, &post));
        }
        Cmd::FindLensProfiles { root, photos } => {
            detach(move || lens_profiles(&root, photos, &post));
        }
        other => videos_and_folders(other, cancel, post),
    }
}

/// Trims, slideshows and growing-up videos, and changes to the library's folders, each on a
/// worker thread.
fn videos_and_folders(command: Cmd, cancel: Cancel, post: Post) {
    match command {
        Cmd::Trim(job) => detach(move || trimming::trim(&job, &cancel, &post)),
        Cmd::Slideshow(showing) => {
            detach(move || trimming::slideshow(&showing, &cancel, &post));
        }
        Cmd::Grow(making) => detach(move || trimming::grow(&making, &cancel, &post)),
        Cmd::AddFolder { root, folder } => detach(move || watching::add(&root, &folder, &post)),
        Cmd::RemoveFolder { root, folder } => {
            detach(move || watching::remove(&root, &folder, &post));
        }
        // WHY: writes, organising and thumbnails go to the shell's own workers
        _ => {}
    }
}

/// Backs the library up, stamped with the time it started.
fn backup(library: PathBuf, folder: PathBuf, deep: bool, cancel: &Cancel, post: &Post) {
    let now = time::OffsetDateTime::now_utc();
    let when = format!(
        "{:04}-{:02}-{:02} {:02}-{:02} UTC",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute()
    );
    let report = |done, total| post.send(tasks::Msg::Progress(Kind::Backup, done, total));
    let plan = sin_library::backup::Plan { library: &library, backup: &folder, stamp: &when, deep };
    let others = sin_library::folders::load(&library);
    let result = sin_library::backup::back_up(plan, &others, cancel, &report);
    post.send(backup::Msg::Done(Box::new(backup::Report { library, folder, when, result })));
}

/// Whether the command asks the system for a file or folder, or to open
/// one.
const fn asks_the_system(command: &Cmd) -> bool {
    matches!(
        command,
        Cmd::PickFolder(_) | Cmd::PickGpx | Cmd::PickMusic | Cmd::PickProfile | Cmd::OpenPath(_)
    )
}

/// Asking the system for a folder, a track or music, or to open a file.
fn system(command: Cmd, post: Post) {
    match command {
        Cmd::PickFolder(purpose) => detach(move || pick(purpose, &post)),
        Cmd::PickGpx => detach(move || pick_track(&post)),
        Cmd::PickMusic => detach(move || pick_song(&post)),
        Cmd::PickProfile => detach(move || pick_screen_profile(&post)),
        Cmd::OpenPath(path) => detach(move || open_path(&path)),
        _ => {}
    }
}

fn pick_screen_profile(post: &Post) {
    if let Some(file) = pick_profile() {
        post.send(colours::Msg::Choose(colours::Colours::Profile(file)));
    }
}

/// Merges what a sync service kept of files two computers changed at once,
/// then reads the library.
fn open(root: &Path, cancel: &Cancel, post: &Post) {
    let cache = cache_folder();
    let merged = sin_library::conflicts::merge_conflicts(root, &organise::system_trash);
    let report = |progress| post.send(load::Msg::Progress(progress));
    let found = sin_library::open(root, cache.as_deref(), cancel, &report)
        .map(|opened| Found {
            opened,
            merged,
            shares: sin_library::load_shares(root),
            gazetteer: cache.as_deref().and_then(sin_cloud::places::load),
            faces: cache.as_deref().map(sin_library::faces::Faces::load).unwrap_or_default(),
            things: cache.as_deref().map(sin_library::things::Things::load).unwrap_or_default(),
            writing: cache.as_deref().map(Writing::load).unwrap_or_default(),
            qualities: cache.as_deref().map(Qualities::load).unwrap_or_default(),
            points: cache.as_deref().map(sin_library::points::Points::load).unwrap_or_default(),
        })
        .map_err(|_| "stopped".to_owned());
    post.send(load::Msg::Done(root.to_path_buf(), Box::new(found)));
}

/// Judges the photos and keeps what was found in the cache, with what
/// earlier runs found.
fn judge(judging: Judging, cancel: &Cancel, post: &Post) {
    judge_into(judging, (cache_folder().as_deref(), cancel), post);
}

fn judge_into(
    Judging { root, photos, mut known }: Judging,
    (cache, cancel): (Option<&Path>, &Cancel),
    post: &Post,
) {
    let report = |done, total| post.send(tasks::Msg::Progress(Kind::Judging, done, total));
    let judged = sin_library::quality::judge(&root, &photos, cancel, &report).map(|judged| {
        known.extend(judged);
        drop(cache.map(|cache| known.save(cache)));
        known
    });
    post.send(judging::Msg::Done(judged));
}

fn picasa(root: &Path, post: &Post) {
    let found = sin_library::read_picasa(root, sin_library::default_contacts().as_deref());
    post.send(tools::Msg::Picasa(Box::new(found)));
}

/// The tracks in the files picked, as one: GPX files, and Google location
/// histories, which can be a month a file.
fn read_tracks(files: &[PathBuf]) -> Result<Track, String> {
    let tracks = files.iter().map(|file| read_track(file)).collect::<Result<Vec<_>, _>>()?;
    Ok(Track::join(tracks))
}

fn read_track(file: &Path) -> Result<Track, String> {
    let named = |why: String| format!("{}: {why}", file.display());
    let is_json = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_json {
        let reader = std::fs::File::open(file).map_err(|e| named(e.to_string()))?;
        sin_catalog::history::parse(std::io::BufReader::new(reader)).map_err(named)
    } else {
        let text = std::fs::read_to_string(file).map_err(|e| named(e.to_string()))?;
        Ok(Track::parse_gpx(&text))
    }
}

fn export(
    root: &Path,
    items: &[ExportItem],
    options: &ExportOptions,
    cancel: &Cancel,
    post: &Post,
) {
    let total = items.len();
    let report = |done| post.send(tasks::Msg::Progress(Kind::Export, done, total));
    let results = sin_library::export::export(root, items, options, cancel, &report);
    let saved = results.iter().filter(|r| r.is_ok()).count();
    let first_error = results
        .iter()
        .find_map(|r| r.as_ref().err())
        .map(|e| format!(" First problem: {e}"))
        .unwrap_or_default();
    post.send(tools::Msg::Finished(
        Kind::Export,
        format!("Exported {saved} of {total} to {}.{first_error}", options.folder.display()),
    ));
}

fn sheets(root: &Path, items: &[SheetItem], folder: &Path, post: &Post) {
    let layout = Layout::default();
    let per_page = usize::try_from(layout.columns).unwrap_or(5) * SHEET_ROWS;
    let cache = cache_folder();
    let mut made = Vec::new();
    for (page, chunk) in items.chunks(per_page.max(1)).enumerate() {
        let image = sheet::compose(root, chunk, layout, cache.as_deref());
        made.push(sheet::save(&image, folder, &format!("contact-sheet-{:02}.jpg", page + 1)));
        post.send(tasks::Msg::Progress(Kind::Sheet, (page + 1) * per_page, items.len()));
    }
    let saved = made.iter().filter(|r| r.is_ok()).count();
    post.send(tools::Msg::Finished(
        Kind::Sheet,
        format!("Saved {saved} contact sheets in {}.", folder.display()),
    ));
}

fn analyse(root: &Path, photos: &[(PathBuf, ContentHash)], cancel: &Cancel, post: &Post) {
    let cache = cache_folder();
    let report = |done, total| post.send(tasks::Msg::Progress(Kind::LookAlikes, done, total));
    let found = sin_library::analyse(root, photos, cache.as_deref(), cancel, &report);
    if let (Ok(found), Some(cache)) = (&found, &cache) {
        let mut known = Looks::load(cache);
        known.extend(found.iter().copied());
        drop(known.save(cache));
    }
    post.send(tools::Msg::Looks(found.map_err(|_| "Stopped comparing.".to_owned())));
}

/// Camera settings from the file and a histogram of its edited thumbnail.
fn details(root: &Path, (path, develop): (PathBuf, Develop), content: ContentHash, post: &Post) {
    let fields = sin_library::details(root, &path);
    let cache = cache_folder();
    let thumbnail = picture::developed_thumbnail(root, &path, content, cache.as_deref(), &develop);
    let histogram = thumbnail.as_ref().map(picture::histogram);
    post.send(tools::Msg::Details(Box::new(Details { path, develop, fields, histogram })));
}

/// The colour of a photo around a point, from a copy small enough to
/// decode quickly, for its white balance.
fn sample(root: &Path, path: PathBuf, point: (f64, f64), post: &Post) {
    let base = picture::base(root, &path, SAMPLE_SIDE);
    let colour = base.and_then(|picture| picture::colour_at(&picture, point, SAMPLE_REACH));
    post.send(retouch::Msg::Sampled { path, colour });
}

/// The red eyes of a photo, as fixes to add.
fn red_eyes(root: &Path, path: PathBuf, turns: u8, post: &Post) {
    let found = sin_library::red_eye::find_red_eyes(root, &path, turns);
    post.send(retouch::Msg::RedEyes { path, found });
}

/// The profile of each photo's lens, from lensfun's database, read once
/// for each batch of photos.
fn lens_profiles(root: &Path, photos: Vec<retouch::Photo>, post: &Post) {
    let lenses = sin_library::lenses::installed();
    let found = photos.into_iter().map(|photo| {
        let found = sin_library::lenses::profile_for(root, &photo.0, &lenses);
        (photo, found)
    });
    post.send(retouch::Msg::LensProfiles(found.collect()));
}

fn pick(purpose: Purpose, post: &Post) {
    if let Some(folder) = pick_folder() {
        post.send(tools::Msg::Picked(purpose, folder));
    }
}

fn pick_song(post: &Post) {
    if let Some(file) = pick_music() {
        post.send(crate::app::library::slideshow::Msg::Music(Some(file)));
    }
}

fn pick_track(post: &Post) {
    if let Some(files) = pick_tracks() {
        post.send(tools::Msg::Track(read_tracks(&files)));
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

/// Searches the photos not searched before, fetching the recognition model
/// first if it is not here yet. Without it faces are still found, but not
/// told apart, and the search is redone once it comes.
fn find_faces(hunt: Hunt, (web, cancel): (&dyn Transport, &Cancel), post: &Post) {
    let Hunt { root, photos, mut known } = hunt;
    let cache = cache_folder();
    let recognizer = recognizer(web, cache.as_deref());
    let note = recognizer.as_ref().err().map(|error| format!("They were not told apart: {error}."));
    let recognizer = recognizer.ok();
    let wanted: Vec<_> = photos
        .into_iter()
        .filter(|(_, content)| known.needs(*content, recognizer.is_some()))
        .collect();
    let report = |done, total| post.send(tasks::Msg::Progress(Kind::Faces, done, total));
    let found =
        sin_library::faces::find_faces(&root, &wanted, recognizer.as_ref(), cancel, &report);
    let found = found.map(|found| {
        known.extend(found);
        if let Some(cache) = &cache {
            drop(known.save(cache));
        }
        Search { index: known, note }
    });
    post.send(faces::Msg::Found(found));
}

fn group_faces(candidates: &[Candidate], post: &Post) {
    post.send(faces::Msg::Grouped(sin_library::faces::group(candidates)));
}

/// The face recogniser, its model downloaded once into the cache.
fn recognizer(web: &dyn Transport, cache: Option<&Path>) -> Result<Recognizer, String> {
    let cache = cache.ok_or("there is no folder to keep the face model in")?;
    let file = sin_cloud::models::fetch_face_model(web, cache)
        .map_err(|error| format!("the face model did not download ({error})"))?;
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    Recognizer::from_bytes(&bytes).map_err(|error| error.to_string())
}

/// Names what the photos show, downloading the model the first time.
fn find_things(hunt: things::Hunt, (web, cancel): (&dyn Transport, &Cancel), post: &Post) {
    let cache = cache_folder();
    let namer = namer(web, cache.as_deref());
    name_things(hunt, namer, (cache.as_deref(), cancel), post);
}

/// Names what the photos show and keeps what it found in the cache.
fn name_things(
    hunt: things::Hunt,
    namer: Result<Namer, String>,
    (cache, cancel): (Option<&Path>, &Cancel),
    post: &Post,
) {
    let things::Hunt { root, photos, mut known } = hunt;
    let report = |done, total| post.send(tasks::Msg::Progress(Kind::Things, done, total));
    let found = namer.and_then(|namer| {
        sin_library::things::find_things(&root, &photos, (&namer, cache), cancel, &report)
    });
    let found = found.map(|found| {
        known.extend(found);
        if let Some(cache) = cache {
            drop(known.save(cache));
        }
        known
    });
    post.send(things::Msg::Found(found));
}

/// The photo namer, its model downloaded once into the cache.
fn namer(web: &dyn Transport, cache: Option<&Path>) -> Result<Namer, String> {
    let cache = cache.ok_or("there is no folder to keep the model in")?;
    let file = sin_cloud::models::fetch_things_model(web, cache).map_err(|error| {
        format!("The model that names what photos show did not download ({error}).")
    })?;
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    Namer::from_bytes(&bytes).map_err(|error| error.to_string())
}

enum Write {
    Save(Save),
    Files(PathBuf, Job),
}

enum Save {
    Meta(PathBuf, Vec<(PathBuf, u16, Meta)>),
    Albums(PathBuf, Albums),
    Shares(PathBuf, Shares),
    Cache(Option<PathBuf>, Kept),
    /// Details to write into photos, and the scan cache to keep their new
    /// hashes in.
    Into(PathBuf, crate::app::library::writeback::Items, Option<PathBuf>),
}

/// What is kept in the cache rather than beside the photos: the models'
/// guesses, as the user corrected them.
pub(super) enum Kept {
    Things(sin_library::things::Things),
    Faces(sin_library::faces::Faces),
}

/// Where binned files go: the system trash, or a stand-in under test.
pub(super) type Binner = fn(&[PathBuf]) -> Result<(), String>;

/// Writes sidecars and albums, and moves files, one after another on a
/// thread of its own, so quick successive edits of one photo land in order
/// and a sidecar write never races the move of its photo.
pub(super) struct Writer {
    jobs: Sender<Write>,
}

impl Writer {
    pub(super) fn start(post: Post) -> Self {
        Self::binning(post, organise::system_trash)
    }

    pub(super) fn binning(post: Post, bin: Binner) -> Self {
        let (jobs, inbox) = channel::<Write>();
        detach(move || {
            for job in inbox {
                write(job, &post, bin);
            }
        });
        Self { jobs }
    }

    pub(super) fn organise(&self, root: PathBuf, job: Job) {
        drop(self.jobs.send(Write::Files(root, job)));
    }

    pub(super) fn write(&self, root: PathBuf, items: Vec<(PathBuf, u16, Meta)>) {
        drop(self.jobs.send(Write::Save(Save::Meta(root, items))));
    }

    pub(super) fn albums(&self, root: PathBuf, albums: Albums) {
        drop(self.jobs.send(Write::Save(Save::Albums(root, albums))));
    }

    pub(super) fn shares(&self, root: PathBuf, shares: Shares) {
        drop(self.jobs.send(Write::Save(Save::Shares(root, shares))));
    }

    /// Writes details into the photos themselves.
    pub(super) fn write_into(
        &self,
        root: PathBuf,
        items: crate::app::library::writeback::Items,
        scans: Option<PathBuf>,
    ) {
        drop(self.jobs.send(Write::Save(Save::Into(root, items, scans))));
    }

    /// Saves corrected guesses into the cache, if there is one.
    pub(super) fn cache(&self, kept: Kept, cache: Option<PathBuf>) {
        drop(self.jobs.send(Write::Save(Save::Cache(cache, kept))));
    }
}

/// Writes each photo's details into it, going on past any that fail, and
/// says which failed.
fn write_into(
    root: &Path,
    items: &crate::app::library::writeback::Items,
    scans: Option<&Path>,
) -> Result<usize, String> {
    let failed: Vec<String> = items
        .iter()
        .filter_map(|(path, first, meta)| {
            sin_library::writeback::write_into(root, path, meta, (*first, scans)).err()
        })
        .collect();
    match failed.as_slice() {
        [] => Ok(items.len()),
        [one] => Err(format!("into the photo {one}")),
        [first, rest @ ..] => Err(format!("into {} photos, such as {first}", rest.len() + 1)),
    }
}

/// Saves the albums, or the shared albums, in the library.
fn save_record(job: Save) -> Result<usize, String> {
    let saved = match job {
        Save::Albums(root, albums) => sin_library::save_albums(&root, &albums),
        Save::Shares(root, shares) => sin_library::save_shares(&root, &shares),
        _ => Ok(()),
    };
    saved.map(|()| 0).map_err(|e| format!("albums: {e}"))
}

/// Does one write the writer was given, and says how it went.
fn write(job: Write, post: &Post, bin: Binner) {
    match job {
        Write::Files(root, job) => {
            post.send(organising::Msg::Done(organise::carry_out(&root, &job, &bin)));
        }
        Write::Save(job) => post.send(edit::Msg::Saved(save(job))),
    }
}

fn save(job: Save) -> Result<usize, String> {
    match job {
        Save::Meta(root, items) => {
            for (relative, copy, meta) in &items {
                write_meta_of(&root, relative, *copy, meta)
                    .map_err(|e| format!("{}: {e}", relative.display()))?;
            }
            Ok(items.len())
        }
        records @ (Save::Albums(..) | Save::Shares(..)) => save_record(records),
        Save::Into(root, items, scans) => write_into(&root, &items, scans.as_deref()),
        Save::Cache(None, _) => Ok(0),
        Save::Cache(Some(cache), Kept::Things(things)) => {
            things.save(&cache).map(|()| 0).map_err(|e| format!("what photos show: {e}"))
        }
        Save::Cache(Some(cache), Kept::Faces(faces)) => {
            faces.save(&cache).map(|()| 0).map_err(|e| format!("faces: {e}"))
        }
    }
}

pub(super) mod describing;
mod family;
mod printing;
mod reading;
mod sharing;
mod trimming;
pub(super) mod watching;

#[cfg(test)]
mod tests;
