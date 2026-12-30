//! Loads pictures on a few worker threads, newest request first, so the
//! thumbnails on screen arrive before the ones scrolled past. The last few
//! photos opened stay decoded, so moving an edit slider redraws at once.
//! In spare time, some of the workers make the thumbnails the cache lacks,
//! so scrolling later finds them ready. A real graphics card, when there is
//! one and it is faster, draws the edited photo in the viewer.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use eframe::egui::{self, ColorImage, TextureOptions};
use image::RgbaImage;
use sin_cloud::http::Transport;
use sin_cloud::tiles::Tiles;
use sin_imaging::{colour, picture, previews, thumbs};

mod ahead;
mod bases;
mod card;
mod detail;
mod full;
mod gate;
mod plan;
mod queue;
mod screen;

pub(crate) use ahead::{Tell, Told};
use bases::Bases;
use queue::Queue;

use super::detach;
use crate::app::library::Making;
use crate::app::library::colours::Colours;
use crate::gallery::{Gallery, Key, Look};

/// Requests beyond this many are dropped, oldest first, and asked for again
/// if they come back on screen.
const QUEUE_LIMIT: usize = 400;
/// How many map tiles are fetched at once.
const FETCHERS: usize = 4;
/// The most pixels handed to the graphics card in one frame: a photo filling
/// the screen, or a screenful of thumbnails. What more arrives together waits
/// for the next frame, so that none is held up.
const PIXELS_A_FRAME: usize = 5_000_000;
/// Pictures shown smaller than they are stay smooth, without shimmering.
const PICTURE: TextureOptions =
    TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));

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

/// Where a worker hands its pictures over, and the window to tell of them.
type To<'a> = (&'a Sender<Finished>, &'a egui::Context);

/// What a worker does until no one takes its pictures.
type Work = fn(&Shared, To<'_>);

/// A picture as loaded, or none if it could not be.
type Finished = (Key, Option<ColorImage>);

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    bases: Bases,
    pace: full::Pace,
    /// As [`Self::pace`], of parts at their own size.
    close: full::Pace,
    tiles: Mutex<Tiles>,
    cache: Option<PathBuf>,
    web: Arc<dyn Transport>,
    /// How many workers may make thumbnails ahead at once.
    spare: usize,
    card: card::Card,
    /// What photos are turned into before they are shown, if not sRGB.
    screen: Mutex<Option<Arc<colour::Screen>>>,
}

impl Shared {
    fn new(
        cache: Option<PathBuf>,
        (web, server): (Arc<dyn Transport>, &str),
        spare: usize,
    ) -> Self {
        let tiles = Tiles::new(server, cache.as_deref().unwrap_or_else(|| Path::new(".")));
        Self {
            queue: Mutex::default(),
            ready: Condvar::new(),
            bases: Bases::default(),
            pace: full::Pace::default(),
            close: full::Pace::default(),
            tiles: Mutex::new(tiles),
            cache,
            web,
            spare,
            card: card::Card::default(),
            screen: Mutex::default(),
        }
    }

    fn line(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct Loader {
    shared: Arc<Shared>,
    pending: HashSet<Key>,
    done: Receiver<Finished>,
    server: String,
    /// A finished picture kept for the next frame.
    held: Option<Finished>,
    colours: Colours,
    /// What the screen makes of colours just chosen, once worked out.
    screen: Option<Receiver<screen::Turned>>,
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
        let workers = std::thread::available_parallelism().map_or(4, usize::from).clamp(2, 6);
        let shared = Arc::new(Shared::new(cache, (web, server), workers / 2));
        let (sender, done) = channel();
        let kinds: [(Work, usize); 3] =
            [(work_on_photos, workers), (work_on_tiles, FETCHERS), (detail::work, 1)];
        for work in kinds.into_iter().flat_map(|(work, count)| std::iter::repeat_n(work, count)) {
            let (shared, sender, ctx) = (Arc::clone(&shared), sender.clone(), ctx.clone());
            detach(move || work(&shared, (&sender, &ctx)));
        }
        Self {
            shared,
            pending: HashSet::new(),
            done,
            server: server.to_owned(),
            held: None,
            colours: Colours::Standard,
            screen: None,
            search: None,
        }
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
        let passed = self.shared.line().keep(&wanted);
        self.forget(passed);
        let fresh = self.fresh(wanted);
        if !fresh.is_empty() {
            let dropped = self.shared.line().ask(fresh, root);
            self.forget(dropped);
            self.shared.ready.notify_all();
        }
    }

    /// Lets these be asked for again.
    fn forget(&mut self, dropped: Vec<Job>) {
        for job in dropped {
            self.pending.remove(&job.key);
        }
    }

    /// The wishes not yet on their way, the newest for each photo, in order.
    fn fresh(&mut self, wanted: Vec<Key>) -> Vec<Key> {
        let mut photos = HashSet::new();
        let mut fresh: Vec<Key> = wanted
            .into_iter()
            .rev()
            .filter(|key| {
                key.place().is_none_or(|(kind, path)| photos.insert((kind, path.to_path_buf())))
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
    /// far the making has got. If `large`, screen-size copies of photos in
    /// added folders follow; if not, those there are go.
    pub(super) fn make_ahead(&self, making: Making, tell: Tell) {
        let Some(cache) = self.shared.cache.clone() else { return };
        let round = self.shared.line().ahead.restart();
        let shared = Arc::clone(&self.shared);
        detach(move || {
            plan::begin_ahead(&shared, (round, &cache), (&making, &tell));
            shared.ready.notify_all();
        });
    }

    /// Stops making thumbnails ahead.
    pub(super) fn stop_ahead(&self) {
        let _round = self.shared.line().ahead.restart();
    }

    /// How many thumbnails have been made ahead, of how many, while some
    /// are left to make.
    #[cfg(test)]
    pub(super) fn ahead(&self) -> Option<(usize, usize)> {
        self.shared.line().ahead.progress()
    }

    /// Hands finished pictures to the gallery, as many as one frame has the
    /// time for; the rest with the next.
    pub(super) fn deliver(&mut self, gallery: &mut Gallery, ctx: &egui::Context) {
        gallery.tell_pace([&self.shared.pace, &self.shared.close].map(full::Pace::last));
        let mut handed = 0;
        while let Some((key, image)) = self.next_finished(&mut handed) {
            self.pending.remove(&key);
            match image.map(|image| ctx.load_texture("picture", image, PICTURE)) {
                Some(texture) => gallery.insert(key, texture),
                None => gallery.fail(key),
            }
        }
        if self.held.is_some() {
            ctx.request_repaint();
        }
    }

    /// The next finished picture, if this frame, having `handed` over so many
    /// pixels, still has the time for it.
    fn next_finished(&mut self, handed: &mut usize) -> Option<Finished> {
        let finished = self.held.take().or_else(|| self.done.try_recv().ok())?;
        let pixels = finished.1.as_ref().map_or(0, |image| image.pixels().len());
        if *handed > 0 && *handed + pixels > PIXELS_A_FRAME {
            self.held = Some(finished);
            return None;
        }
        *handed += pixels;
        Some(finished)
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

impl Drop for Loader {
    /// Stops the work ahead, which no one is left to see, and waits for
    /// the graphics card to be let go of: a driver still at work while the
    /// app exits crashes it.
    fn drop(&mut self) {
        self.stop_ahead();
        self.shared.card.close();
        let _ended = self.search.take().map(JoinHandle::join);
    }
}

fn work_on_photos(shared: &Shared, to: To<'_>) {
    loop {
        match next(shared) {
            Task::Ahead(photo) => make_ahead(shared, &photo),
            Task::Asked(job) if !answer(shared, &job, to) => return,
            Task::Asked(_) => {}
        }
    }
}

fn work_on_tiles(shared: &Shared, to: To<'_>) {
    while answer(shared, &next_tile(shared), to) {}
}

/// Loads the picture asked for and hands it over.
fn answer(shared: &Shared, job: &Job, to: To<'_>) -> bool {
    finish(shared, (&job.key, load(shared, job)), to)
}

/// Hands a picture over, ready for the screen; false once no one takes it.
fn finish(shared: &Shared, (key, image): (&Key, Option<RgbaImage>), (sender, ctx): To<'_>) -> bool {
    let image = image.map(|rgba| to_color(&shown(shared, key, rgba)));
    let is_taken = sender.send((key.clone(), image)).is_ok();
    shared.line().done(key);
    // WHY: a newer picture of the same photo may have waited for this one
    shared.ready.notify_all();
    ctx.request_repaint();
    is_taken
}

/// Makes a thumbnail ahead, then lets another worker take the next one.
/// Progress is told only when the whole percent moves, and while the list
/// is held, so counts arrive in order; what the cache holds is told once
/// all are made.
fn make_ahead(shared: &Shared, photo: &ahead::Photo) {
    let cache = shared.cache.as_deref();
    if let Some(cache) = cache {
        // WHY: a photo that cannot be read is tried again when it is shown
        let make = if photo.large { previews::keep } else { picture::keep_thumbnail };
        let _made = make((&photo.root, &photo.path), photo.content, cache);
    }
    let mut queue = shared.line();
    let large = queue.ahead.has_large();
    let last = queue.ahead.finish(photo.round).and_then(|(done, total, tell)| {
        tell(Told::Progress(done, total));
        (done == total).then_some(tell)
    });
    drop(queue);
    // WHY: one waiting may be of those that fetch map tiles alone
    shared.ready.notify_all();
    if let (Some(tell), Some(cache)) = (last, cache) {
        if large {
            tell(Told::Large(previews::usage(cache)));
        }
        tell(Told::Usage(thumbs::usage(cache)));
    }
}

/// The newest picture asked for, else a thumbnail to make ahead when few
/// workers are making them; waits until there is one.
fn next(shared: &Shared) -> Task {
    let mut queue = shared.line();
    loop {
        if let Some(job) = queue.take() {
            return Task::Asked(Box::new(job));
        }
        if let Some(photo) = queue.ahead.take(shared.spare) {
            return Task::Ahead(photo);
        }
        queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
    }
}

/// The newest map tile asked for; waits until there is one.
fn next_tile(shared: &Shared) -> Job {
    let mut queue = shared.line();
    loop {
        if let Some(job) = queue.tiles.pop() {
            return job;
        }
        queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
    }
}

fn load(shared: &Shared, job: &Job) -> Option<RgbaImage> {
    let cache = shared.cache.as_deref();
    match &job.key {
        Key::Thumb(Look { path, content, develop }, side) => {
            let photo = (job.root.as_deref()?, path.as_path());
            picture::developed_thumbnail_at(photo, (*content, cache), (develop, *side))
        }
        Key::Full(look, side) => full::full(shared, job.root.as_deref()?, (look, *side)),
        Key::Tile(tile) => {
            let tiles = shared.tiles.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let bytes = tiles.fetch(shared.web.as_ref(), *tile).ok()?;
            image::load_from_memory(&bytes).ok().map(|image| image.to_rgba8())
        }
        // WHY: the worker that keeps the whole photo makes these
        Key::Part(..) => None,
    }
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
