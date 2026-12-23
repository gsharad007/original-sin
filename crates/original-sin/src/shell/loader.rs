//! Loads pictures on a few worker threads, newest request first, so the
//! thumbnails on screen arrive before the ones scrolled past. The last few
//! photos opened stay decoded, so moving an edit slider redraws at once.
//! In spare time, some of the workers make the thumbnails the cache lacks,
//! so scrolling later finds them ready. A real graphics card, when there is
//! one and it is faster, draws the edited photo in the viewer.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use eframe::egui::{self, ColorImage, TextureOptions};
use image::{DynamicImage, RgbaImage};
use sin_cloud::http::Transport;
use sin_cloud::tiles::Tiles;
use sin_core::ContentHash;
use sin_imaging::{colour, picture, thumbs};

mod ahead;
mod card;
mod gate;

use ahead::Ahead;
pub(crate) use ahead::{Tell, Told};

use super::detach;
use crate::app::library::colours::Colours;
use crate::gallery::{Gallery, Key};

/// The longest side of the picture shown in the viewer.
const SCREEN_SIDE: u32 = 2560;
/// The longest side kept decoded, with room for a crop to keep its detail.
const BASE_SIDE: u32 = SCREEN_SIDE * 3 / 2;
/// How many decoded photos are kept for editing.
const BASES: usize = 3;
/// Requests beyond this many are dropped, oldest first, and asked for again
/// if they come back on screen.
const QUEUE_LIMIT: usize = 400;

struct Job {
    key: Key,
    root: Option<PathBuf>,
}

/// What a worker does next. A job holds a whole recipe, so it is boxed to
/// keep the other kind small.
enum Task {
    Asked(Box<Job>),
    Ahead(ahead::Photo),
}

type Base = ((PathBuf, ContentHash), Arc<DynamicImage>);

/// The pictures asked for, newest last, and the thumbnails to make ahead.
#[derive(Default)]
struct Queue {
    asked: Vec<Job>,
    ahead: Ahead,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    bases: Mutex<VecDeque<Base>>,
    tiles: Mutex<Tiles>,
    cache: Option<PathBuf>,
    web: Arc<dyn Transport>,
    /// How many workers may make thumbnails ahead at once.
    spare: usize,
    card: card::Card,
    /// What photos are turned into before they are shown, if not sRGB.
    screen: Mutex<Option<Arc<colour::Screen>>>,
}

pub(super) struct Loader {
    shared: Arc<Shared>,
    pending: HashSet<Key>,
    done: Receiver<(Key, Option<ColorImage>)>,
    server: String,
    colours: Colours,
    /// Looks for a graphics card.
    search: Option<JoinHandle<()>>,
}

impl Loader {
    pub(super) fn start(
        ctx: &egui::Context,
        cache: Option<PathBuf>,
        web: Arc<dyn Transport>,
        server: &str,
    ) -> Self {
        let tiles = Tiles::new(server, cache.as_deref().unwrap_or_else(|| Path::new(".")));
        let workers = std::thread::available_parallelism().map_or(4, usize::from).clamp(2, 6);
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            ready: Condvar::new(),
            bases: Mutex::new(VecDeque::new()),
            tiles: Mutex::new(tiles),
            cache,
            web,
            spare: workers / 2,
            card: card::Card::default(),
            screen: Mutex::new(None),
        });
        let (sender, done) = channel();
        for _ in 0..workers {
            let (shared, sender, ctx) = (Arc::clone(&shared), sender.clone(), ctx.clone());
            detach(move || work(&shared, &sender, &ctx));
        }
        let (pending, server, colours) = (HashSet::new(), server.to_owned(), Colours::Standard);
        Self { shared, pending, done, server, colours, search: None }
    }

    /// Looks for a graphics card to draw edits with, in the background, as
    /// the `SIN_GPU` setting allows, and says which it found. Until then,
    /// and without one, the CPU draws.
    pub(super) fn find_card(
        &mut self,
        setting: Option<String>,
        found: impl FnOnce(String) + Send + 'static,
    ) {
        let shared = Arc::clone(&self.shared);
        self.search = Some(std::thread::spawn(move || {
            shared.card.find(card::allowed(setting.as_deref()));
            if let Some(name) = shared.card.name() {
                found(name.to_owned());
            }
        }));
    }

    /// Queues the pictures that are wanted and not already on their way.
    /// Of several wishes for one photo, only the newest is kept.
    pub(super) fn request(&mut self, wanted: Vec<Key>, root: Option<&Path>) {
        let fresh = self.fresh(wanted);
        if fresh.is_empty() {
            return;
        }
        let mut queue = self.shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
        let asked = &mut queue.asked;
        let superseded = |job: &Job| {
            let photo = job.key.photo();
            photo.is_some() && fresh.iter().any(|key| key.photo() == photo && *key != job.key)
        };
        for dropped in asked.extract_if(.., |job| superseded(job)) {
            self.pending.remove(&dropped.key);
        }
        asked.extend(fresh.into_iter().map(|key| Job { key, root: root.map(Path::to_path_buf) }));
        let excess = asked.len().saturating_sub(QUEUE_LIMIT);
        for dropped in asked.drain(..excess) {
            self.pending.remove(&dropped.key);
        }
        drop(queue);
        self.shared.ready.notify_all();
    }

    /// The wishes not yet on their way, the newest for each photo, in order.
    fn fresh(&mut self, wanted: Vec<Key>) -> Vec<Key> {
        let mut photos = HashSet::new();
        let mut fresh: Vec<Key> = wanted
            .into_iter()
            .rev()
            .filter(|key| {
                key.photo().is_none_or(|(kind, path)| photos.insert((kind, path.to_path_buf())))
            })
            .filter(|key| self.pending.insert(key.clone()))
            .collect();
        fresh.reverse();
        fresh
    }

    /// Makes, in spare time and in this order, the thumbnails of these
    /// photos that the cache lacks, in place of any asked for before. The
    /// cache is first trimmed to make room under `limit` bytes, and only
    /// as many are made as then fit; `tell` hears what it holds and how
    /// far the making has got.
    pub(super) fn make_ahead(
        &self,
        root: PathBuf,
        photos: Vec<(PathBuf, ContentHash)>,
        limit: u64,
        tell: Tell,
    ) {
        let Some(cache) = self.shared.cache.clone() else { return };
        let round = {
            let mut queue = self.lock();
            queue.ahead.restart();
            queue.ahead.round()
        };
        let shared = Arc::clone(&self.shared);
        detach(move || {
            let (missing, usage) = plan(&cache, photos, limit);
            tell(Told::Usage(usage));
            let total = missing.len();
            let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
            // WHY: told while the list is held, so no count can overtake it
            if queue.ahead.fill(round, root.into(), missing, Arc::clone(&tell)) {
                tell(Told::Progress(0, total));
            }
            drop(queue);
            shared.ready.notify_all();
        });
    }

    /// Stops making thumbnails ahead.
    pub(super) fn stop_ahead(&self) {
        self.lock().ahead.restart();
    }

    /// How many thumbnails have been made ahead, of how many, while some
    /// are left to make.
    #[cfg(test)]
    pub(super) fn ahead(&self) -> Option<(usize, usize)> {
        self.lock().ahead.progress()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.shared.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands finished pictures to the gallery.
    pub(super) fn deliver(&mut self, gallery: &mut Gallery, ctx: &egui::Context) {
        while let Ok((key, image)) = self.done.try_recv() {
            self.pending.remove(&key);
            match image {
                Some(image) => {
                    gallery.insert(key, ctx.load_texture("picture", image, TextureOptions::LINEAR));
                }
                None => gallery.fail(key),
            }
        }
    }

    /// Switches tile servers; true when the old tiles must be forgotten.
    pub(super) fn set_server(&mut self, server: &str) -> bool {
        if self.server == server {
            return false;
        }
        server.clone_into(&mut self.server);
        let cache = self.shared.cache.clone().unwrap_or_else(|| PathBuf::from("."));
        *self.shared.tiles.lock().unwrap_or_else(PoisonError::into_inner) =
            Tiles::new(server, &cache);
        self.pending.retain(|key| !matches!(key, Key::Tile(_)));
        true
    }
}

impl Loader {
    /// Shows photos in the screen's colours from now on; whether they
    /// changed, and if so whether they can be used. Pictures on their way
    /// in the old colours are let through.
    pub(super) fn set_colours(&mut self, colours: &Colours) -> Option<Result<(), String>> {
        if self.colours == *colours {
            return None;
        }
        colours.clone_into(&mut self.colours);
        let screen = screen(colours).map(|screen| screen.map(Arc::new));
        let used = screen.as_ref().map(|_| ()).map_err(Clone::clone);
        *self.shared.screen.lock().unwrap_or_else(PoisonError::into_inner) = screen.ok().flatten();
        Some(used)
    }
}

/// What sRGB is turned into for a screen showing these colours.
fn screen(colours: &Colours) -> Result<Option<colour::Screen>, String> {
    match colours {
        Colours::Standard => Ok(None),
        Colours::Wide => colour::Screen::display_p3().map(Some),
        Colours::Profile(file) => {
            let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
            colour::Screen::from_profile(&bytes).map(Some)
        }
    }
}

/// The photos whose thumbnails the cache lacks, as many as fit under
/// `limit` once it is trimmed to make room, and what it then holds.
fn plan(
    cache: &Path,
    photos: Vec<(PathBuf, ContentHash)>,
    limit: u64,
) -> (VecDeque<(PathBuf, ContentHash)>, thumbs::Usage) {
    let keep: HashSet<_> = photos.iter().map(|(_, content)| *content).collect();
    let mut missing: VecDeque<_> = photos
        .into_iter()
        .filter(|(_, content)| !picture::thumbnail_file(cache, *content).exists())
        .collect();
    let usage = thumbs::trim(cache, limit, missing.len(), &keep);
    missing.truncate(usage.room(limit));
    (missing, usage)
}

impl Drop for Loader {
    /// Stops the work ahead, which no one is left to see, and waits for
    /// the graphics card to be let go of: a driver still at work while the
    /// app exits crashes it.
    fn drop(&mut self) {
        self.lock().ahead.restart();
        self.shared.card.close();
        let _ended = self.search.take().map(JoinHandle::join);
    }
}

fn work(shared: &Shared, sender: &Sender<(Key, Option<ColorImage>)>, ctx: &egui::Context) {
    loop {
        match next(shared) {
            Task::Asked(job) => {
                let image = load(shared, &job).map(|rgba| to_color(&shown(shared, &job.key, rgba)));
                if sender.send((job.key, image)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            Task::Ahead(photo) => make_ahead(shared, &photo),
        }
    }
}

/// Makes a thumbnail ahead, then lets another worker take the next one.
/// Progress is told only when the whole percent moves, and while the list
/// is held, so counts arrive in order; what the cache holds is told once
/// all are made.
fn make_ahead(shared: &Shared, photo: &ahead::Photo) {
    let cache = shared.cache.as_deref();
    if let Some(cache) = cache {
        // WHY: a photo that cannot be read is tried again when it is shown
        let _made = picture::keep_thumbnail(&photo.root, &photo.path, photo.content, cache);
    }
    let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
    let last = queue.ahead.finish(photo.round).and_then(|(done, total, tell)| {
        tell(Told::Progress(done, total));
        (done == total).then_some(tell)
    });
    drop(queue);
    shared.ready.notify_one();
    if let (Some(tell), Some(cache)) = (last, cache) {
        tell(Told::Usage(thumbs::usage(cache)));
    }
}

/// The newest picture asked for, else a thumbnail to make ahead when few
/// workers are making them; waits until there is one.
fn next(shared: &Shared) -> Task {
    let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if let Some(job) = queue.asked.pop() {
            return Task::Asked(Box::new(job));
        }
        if let Some(photo) = queue.ahead.take(shared.spare) {
            return Task::Ahead(photo);
        }
        queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
    }
}

fn load(shared: &Shared, job: &Job) -> Option<RgbaImage> {
    match &job.key {
        Key::Thumb { path, content, develop } => {
            let cache = shared.cache.as_deref();
            picture::developed_thumbnail(job.root.as_deref()?, path, *content, cache, develop)
        }
        Key::Full { path, content, develop } => {
            let base = base(shared, job.root.as_deref()?, path, *content)?;
            Some(shared.card.developed((path, *content), &base, develop, SCREEN_SIDE))
        }
        Key::Tile(tile) => {
            let tiles = shared.tiles.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let bytes = tiles.fetch(shared.web.as_ref(), *tile).ok()?;
            image::load_from_memory(&bytes).ok().map(|image| image.to_rgba8())
        }
    }
}

/// The photo decoded, from the few kept or from its file.
fn base(
    shared: &Shared,
    root: &Path,
    path: &Path,
    content: ContentHash,
) -> Option<Arc<DynamicImage>> {
    let name = (path.to_path_buf(), content);
    let kept = {
        let bases = shared.bases.lock().unwrap_or_else(PoisonError::into_inner);
        bases.iter().find(|(n, _)| *n == name).map(|(_, b)| Arc::clone(b))
    };
    if kept.is_some() {
        return kept;
    }
    let decoded = Arc::new(picture::base(root, path, BASE_SIDE)?);
    let mut bases = shared.bases.lock().unwrap_or_else(PoisonError::into_inner);
    bases.push_back((name, Arc::clone(&decoded)));
    if bases.len() > BASES {
        bases.pop_front();
    }
    drop(bases);
    Some(decoded)
}

/// A picture as the screen should be given it: a photo in the screen's
/// colours, a map tile as it came.
fn shown(shared: &Shared, key: &Key, picture: RgbaImage) -> RgbaImage {
    let screen = shared.screen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    match screen {
        Some(screen) if !matches!(key, Key::Tile(_)) => screen.show(picture),
        _ => picture,
    }
}

fn to_color(image: &RgbaImage) -> ColorImage {
    let size = [image.width(), image.height()].map(|side| usize::try_from(side).unwrap_or(0));
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

#[cfg(test)]
mod tests;
