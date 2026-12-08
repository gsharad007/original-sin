//! Loads pictures on a few worker threads, newest request first, so the
//! thumbnails on screen arrive before the ones scrolled past.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use eframe::egui::{self, ColorImage, TextureOptions};
use image::RgbaImage;
use sin_catalog::Rotation;
use sin_cloud::http::Transport;
use sin_cloud::tiles::Tiles;
use sin_library::picture;

use super::detach;
use crate::gallery::{Gallery, Key};

/// The longest side of the picture shown in the viewer.
const SCREEN_SIDE: u32 = 2560;
/// Requests beyond this many are dropped, oldest first, and asked for again
/// if they come back on screen.
const QUEUE_LIMIT: usize = 400;

struct Job {
    key: Key,
    root: Option<PathBuf>,
}

struct Shared {
    queue: Mutex<Vec<Job>>,
    ready: Condvar,
    tiles: Mutex<Tiles>,
    cache: Option<PathBuf>,
    web: Arc<dyn Transport>,
}

pub(super) struct Loader {
    shared: Arc<Shared>,
    pending: HashSet<Key>,
    done: Receiver<(Key, Option<ColorImage>)>,
    server: String,
}

impl Loader {
    pub(super) fn start(
        ctx: &egui::Context,
        cache: Option<PathBuf>,
        web: Arc<dyn Transport>,
        server: &str,
    ) -> Self {
        let tiles = Tiles::new(server, cache.as_deref().unwrap_or_else(|| Path::new(".")));
        let shared = Arc::new(Shared {
            queue: Mutex::new(Vec::new()),
            ready: Condvar::new(),
            tiles: Mutex::new(tiles),
            cache,
            web,
        });
        let (sender, done) = channel();
        let workers = std::thread::available_parallelism().map_or(4, usize::from).clamp(2, 6);
        for _ in 0..workers {
            let (shared, sender, ctx) = (Arc::clone(&shared), sender.clone(), ctx.clone());
            detach(move || work(&shared, &sender, &ctx));
        }
        Self { shared, pending: HashSet::new(), done, server: server.to_owned() }
    }

    /// Queues the pictures that are wanted and not already on their way.
    pub(super) fn request(&mut self, wanted: Vec<Key>, root: Option<&Path>) {
        let fresh: Vec<Key> =
            wanted.into_iter().filter(|key| self.pending.insert(key.clone())).collect();
        if fresh.is_empty() {
            return;
        }
        let mut queue = self.shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.extend(fresh.into_iter().map(|key| Job { key, root: root.map(Path::to_path_buf) }));
        let excess = queue.len().saturating_sub(QUEUE_LIMIT);
        for dropped in queue.drain(..excess) {
            self.pending.remove(&dropped.key);
        }
        drop(queue);
        self.shared.ready.notify_all();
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

fn work(shared: &Shared, sender: &Sender<(Key, Option<ColorImage>)>, ctx: &egui::Context) {
    loop {
        let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
        while queue.is_empty() {
            queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
        }
        let Some(job) = queue.pop() else { continue };
        drop(queue);
        let image = load(shared, &job).map(|rgba| to_color(&rgba));
        if sender.send((job.key, image)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn load(shared: &Shared, job: &Job) -> Option<RgbaImage> {
    match &job.key {
        Key::Thumb { path, content } => {
            picture::thumbnail(job.root.as_deref()?, path, *content, shared.cache.as_deref())
        }
        Key::Full { path, .. } => {
            picture::display(job.root.as_deref()?, path, SCREEN_SIDE, Rotation::default())
        }
        Key::Tile(tile) => {
            let tiles = shared.tiles.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let bytes = tiles.fetch(shared.web.as_ref(), *tile).ok()?;
            image::load_from_memory(&bytes).ok().map(|image| image.to_rgba8())
        }
    }
}

fn to_color(image: &RgbaImage) -> ColorImage {
    let size = [image.width(), image.height()].map(|side| usize::try_from(side).unwrap_or(0));
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

#[cfg(test)]
mod tests;
