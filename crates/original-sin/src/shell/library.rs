//! Effects of the library browser: opening, saving sidecars and albums, and
//! the batch tools.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_catalog::Develop;
use sin_catalog::gpx::Track;
use sin_cloud::http::Transport;
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_faces::Recognizer;
use sin_imaging::kept::Kept as _;
use sin_imaging::picture;
use sin_library::organise;
use sin_output::export::{ExportItem, ExportOptions};
use sin_output::sheet::{self, Layout, SheetItem};
use sin_sight::looks::Looks;
use sin_sight::quality::Qualities;
use sin_sight::writing::Writing;
use sin_things::Namer;

use super::{Post, cache_folder, detach};
use crate::app::library::faces::{self, Hunt, Search};
use crate::app::library::judging::Judging;
use crate::app::library::load::{self, Found};
use crate::app::library::{Cmd, Details, alikes, judging, retouch, things, tools};
use crate::app::tasks::{self, Kind};
use downloading::Downloading;

mod writer;
pub(super) use backing::run_once_saved;
pub(super) use writer::{Kept, Writer};

const SHEET_ROWS: usize = 6;
/// The side of the copy a white balance is picked on, and how many of its
/// pixels either side of the point are averaged, to see past noise.
const SAMPLE_SIDE: u32 = 1024;
const SAMPLE_REACH: u32 = 3;

pub(super) fn run(command: Cmd, post: Post, cancel: Cancel, web: Arc<dyn Transport>) {
    match command {
        Cmd::Open { root, again } => detach(move || open((&root, again), &cancel, &post)),
        Cmd::Export { root, items, options } => {
            detach(move || export(&root, &items, &options, &cancel, &post));
        }
        Cmd::Sheet { root, items, folder, again } => {
            detach(move || sheets(&root, &items, (&folder, again), &cancel, &post));
        }
        Cmd::ReadPicasa { root } => detach(move || picasa(&root, &post)),
        Cmd::ReadPictures(reading) => detach(move || read_pictures(&reading, &cancel, &post)),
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
        Cmd::ReadMaking(asking) => detach(move || remaking::read(asking, &post)),
        Cmd::Sample { root, path, point } => detach(move || sample(&root, path, point, &post)),
        Cmd::GroupFaces(faces) => detach(move || group_faces(&faces, &post)),
        Cmd::FindRedEyes { root, path, turns } => {
            detach(move || red_eyes(&root, path, turns, &post));
        }
        Cmd::FindLensProfiles { root, photos } => {
            detach(move || lens_profiles(&root, photos, &post));
        }
        other => videos_and_folders(other, cancel, post),
    }
}

/// Trims, slideshows and growing-up videos, and changes to the library's
/// folders, each on a worker thread; and what is left asks the system.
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
        other => dialogs::ask(other, post),
    }
}

/// The time now, as earlier copies are filed under.
pub(super) fn stamp() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02} {:02}-{:02} UTC",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute()
    )
}

/// Opens the library, unless its folder is gone, which would otherwise
/// look like a library with nothing in it.
fn open((root, again): (&Path, bool), cancel: &Cancel, post: &Post) {
    if root.is_dir() {
        return read((root, again), cancel, post);
    }
    let gone = format!("{} is not there. If it is on another disk, plug that in.", root.display());
    post.send(load::Msg::Done(root.to_path_buf(), Box::new(Err(gone))));
}

/// Merges what a sync service kept of files two computers changed at once,
/// then reads the library.
fn read((root, again): (&Path, bool), cancel: &Cancel, post: &Post) {
    let cache = cache_folder();
    let merged = sin_library::conflicts::merge_conflicts(root, &organise::system_trash);
    let report = |progress| post.send(load::Msg::Progress(progress));
    let cached = sin_library::Cached { folder: cache.as_deref(), again };
    let found = sin_library::open(root, cached, cancel, &report)
        .map(|opened| Found { opened, again, merged, ..known(root, cache.as_deref()) }.readied())
        .map_err(|_| load::STOPPED.to_owned());
    post.send(load::Msg::Done(root.to_path_buf(), Box::new(found)));
}

/// What the library keeps of its shared albums, and the cache of its photos.
fn known(root: &Path, cache: Option<&Path>) -> Found {
    let shares = sin_library::load_shares(root);
    let Some(cache) = cache else { return Found { shares, ..Found::default() } };
    Found {
        shares,
        gazetteer: sin_cloud::places::load(cache),
        faces: sin_sight::faces::Faces::load(cache),
        things: sin_sight::things::Things::load(cache),
        writing: Writing::load(cache),
        qualities: Qualities::load(cache),
        points: sin_sight::points::Points::load(cache),
        ..Found::default()
    }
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
    let report = post.progress(Kind::Judging);
    let mut saved = None;
    let judged = sin_sight::quality::judge(&root, &photos, cancel, &report).map(|judged| {
        known.extend(judged);
        saved = cache.map(|cache| known.save(cache));
        known
    });
    post.send(judging::Msg::Done(judged));
    tell_unkept(saved, post);
}

/// Says so if what was found could not be kept in the cache, as the same work
/// is then done again next time.
fn tell_unkept(saved: Option<std::io::Result<()>>, post: &Post) {
    if let Some(Err(why)) = saved {
        post.send(tools::Msg::Unkept(why.to_string()));
    }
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
    let report = post.done_of(Kind::Export, total);
    let results = sin_output::export::export(root, items, options, cancel, &report);
    let (saved, problem) = how_saved(&results);
    post.send(tools::Msg::Finished(
        Kind::Export,
        format!("Exported {saved} of {total} to {}.{problem}", options.folder.display()),
    ));
}

/// How many files were saved, and what to tell of the first that was not.
fn how_saved<T, E: std::fmt::Display>(results: &[Result<T, E>]) -> (usize, String) {
    let problem = results.iter().find_map(|result| result.as_ref().err());
    let problem = problem.map(|why| format!(" First problem: {why}")).unwrap_or_default();
    (results.iter().filter(|result| result.is_ok()).count(), problem)
}

/// Makes the sheets in the folder: pages of these photos, or again the one
/// of this name and layout that holds them all.
fn sheets(
    root: &Path,
    items: &[SheetItem],
    (folder, again): (&Path, Option<(String, Layout)>),
    cancel: &Cancel,
    post: &Post,
) {
    let (name, layout) = again.unzip();
    let layout = layout.unwrap_or_default();
    let rows = if name.is_some() { items.len() } else { SHEET_ROWS };
    let per_page = usize::try_from(layout.columns).unwrap_or(5) * rows;
    let cache = cache_folder();
    let mut made = Vec::new();
    let pages = items.chunks(per_page.max(1)).take_while(|_| !cancel.is_requested());
    for (page, chunk) in pages.enumerate() {
        let image = sheet::compose(root, chunk, layout, cache.as_deref());
        let numbered = || format!("contact-sheet-{:02}.jpg", page + 1);
        let name = name.clone().unwrap_or_else(numbered);
        made.push(sheet::save(&image, (folder, &name), &layout.making(chunk)));
        let done = ((page + 1) * per_page).min(items.len());
        post.send(tasks::Msg::Progress(Kind::Sheet, done, items.len()));
    }
    post.send(tools::Msg::Finished(Kind::Sheet, sheets_told(&made, folder)));
}

fn sheets_told<T, E: std::fmt::Display>(made: &[Result<T, E>], folder: &Path) -> String {
    let (saved, problem) = how_saved(made);
    let sheets = if saved == 1 { "contact sheet" } else { "contact sheets" };
    format!("Saved {saved} {sheets} in {}.{problem}", folder.display())
}

fn analyse(root: &Path, photos: &[(PathBuf, ContentHash)], cancel: &Cancel, post: &Post) {
    let cache = cache_folder();
    let report = post.progress(Kind::LookAlikes);
    let found = sin_sight::looks::analyse(root, photos, cache.as_deref(), cancel, &report);
    let learnt = found.as_ref().ok().map(|found| found.iter().copied());
    let saved = learnt.and_then(|new| remember(cache, |known| known.extend(new)));
    post.send(tools::Msg::Looks(found.map_err(|_| "Stopped comparing.".to_owned())));
    tell_unkept(saved, post);
}

/// Adds to what the cache knows of how photos look.
fn remember(cache: Option<PathBuf>, learn: impl FnOnce(&mut Looks)) -> Option<std::io::Result<()>> {
    let cache = cache?;
    let mut known = Looks::load(&cache);
    learn(&mut known);
    Some(known.save(&cache))
}

/// Reads whether photos hold one picture, and keeps what it found.
fn read_pictures(reading: &alikes::Reading, cancel: &Cancel, post: &Post) {
    let found = sin_sight::looks::pictures(&reading.root, &reading.photos, cancel);
    let found = found.unwrap_or_default();
    let saved = remember(cache_folder(), |known| known.see_pictures(found.iter().copied()));
    post.send(alikes::Msg::Pictures(found));
    tell_unkept(saved, post);
}

/// Camera settings from the file, what it was made from, and a histogram
/// of its edited thumbnail if it is a photo.
fn details(root: &Path, (path, develop): (PathBuf, Develop), content: ContentHash, post: &Post) {
    let fields = sin_library::details(root, &path);
    let cache = cache_folder();
    let draw = || picture::developed_thumbnail(root, &path, content, cache.as_deref(), &develop);
    let thumbnail = if sin_imaging::video::is_video(&path) { None } else { draw() };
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
    let found = sin_sight::red_eye::find_red_eyes(root, &path, turns);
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
    let model = (Kind::Faces, sin_cloud::models::FACE_MODEL_MEGABYTES);
    let recognizer = recognizer(&Downloading::new((web, cancel), post, model), cache.as_deref());
    let note = recognizer.as_ref().err().map(|error| format!("They were not told apart: {error}."));
    let recognizer = recognizer.ok();
    let wanted: Vec<_> = photos
        .into_iter()
        .filter(|(_, content)| known.needs(*content, recognizer.is_some()))
        .collect();
    let report = post.progress(Kind::Faces);
    let found = sin_sight::faces::find_faces(&root, &wanted, recognizer.as_ref(), cancel, &report);
    let mut saved = None;
    let found = found.map(|found| {
        known.extend(found);
        saved = cache.as_deref().map(|cache| known.save(cache));
        Search { index: known, note }
    });
    post.send(faces::Msg::Found(found));
    tell_unkept(saved, post);
}

fn group_faces(faces: &faces::Gathering, post: &Post) {
    let groups = sin_sight::faces::group(&faces.candidates());
    post.send(faces::Msg::Grouped(faces.asked, groups));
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
    let model = (Kind::Things, sin_cloud::models::THINGS_MODEL_MEGABYTES);
    let namer = namer(&Downloading::new((web, cancel), post, model), cache.as_deref());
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
    let report = post.progress(Kind::Things);
    let found = namer.and_then(|namer| {
        sin_sight::things::find_things(&root, &photos, (&namer, cache), cancel, &report)
    });
    let mut saved = None;
    let found = found.map(|found| {
        known.extend(found);
        saved = cache.map(|cache| known.save(cache));
        known
    });
    post.send(things::Msg::Found(found));
    tell_unkept(saved, post);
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

mod backing;
pub(super) mod describing;
mod dialogs;
mod downloading;
mod family;
mod printing;
mod reading;
mod remaking;
mod sharing;
mod trimming;
pub(super) mod watching;

#[cfg(test)]
mod tests;
