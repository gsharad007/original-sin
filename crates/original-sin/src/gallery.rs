//! Pictures on the GPU: thumbnails, the photo in the viewer and map tiles.
//!
//! Views ask for what they draw; what is missing is noted, loaded in the
//! background by the shell and drawn on a later frame. Photos are keyed by
//! their edits too, and while an edited picture loads the last one of the
//! same photo stands in, so editing never flashes an empty frame.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use eframe::egui::TextureHandle;
use sin_catalog::map::TileKey;
use sin_catalog::{Develop, Entry};
use sin_core::ContentHash;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Thumb { path: PathBuf, content: ContentHash, develop: Develop },
    Full { path: PathBuf, content: ContentHash, develop: Develop },
    Tile(TileKey),
}

impl Key {
    #[must_use]
    pub fn thumb(entry: &Entry) -> Self {
        Self::Thumb {
            path: entry.path().to_path_buf(),
            content: entry.facts.content,
            develop: entry.meta.develop.clone(),
        }
    }

    #[must_use]
    pub fn full(entry: &Entry) -> Self {
        Self::full_with(entry, entry.meta.develop.clone())
    }

    /// The photo drawn with `develop` instead of its saved edits.
    #[must_use]
    pub fn full_with(entry: &Entry, develop: Develop) -> Self {
        Self::Full { path: entry.path().to_path_buf(), content: entry.facts.content, develop }
    }

    /// The kind and photo, the same whatever the edits.
    #[must_use]
    pub fn photo(&self) -> Option<(usize, &Path)> {
        match self {
            Self::Thumb { path, .. } | Self::Full { path, .. } => Some((self.kind(), path)),
            Self::Tile(_) => None,
        }
    }

    const fn kind(&self) -> usize {
        match self {
            Self::Thumb { .. } => 0,
            Self::Full { .. } => 1,
            Self::Tile(_) => 2,
        }
    }
}

/// How many pictures of each kind stay in memory at least: twice as many
/// are kept as the last frame drew, so small thumbnails on a big screen
/// never push each other out. Full pictures: four compared, the two either
/// side, and two to spare.
const KEEP: [usize; 3] = [600, 8, 400];

/// The video playing in the viewer, as the player last drew it.
#[derive(Clone)]
pub struct Showing {
    /// The video's full path.
    pub path: PathBuf,
    /// The newest picture, once one has been decoded.
    pub texture: Option<TextureHandle>,
    /// How far in it is, and how long it is, in seconds.
    pub at: f64,
    pub duration: f64,
    pub playing: bool,
    pub muted: bool,
    /// Why it cannot play, if it cannot.
    pub problem: Option<String>,
}

/// How many seconds until a picture that could not be had is asked for
/// again; twice as many each time it fails, up to so many.
const AGAIN: f64 = 15.0;
const AT_MOST: f64 = 240.0;

/// A picture that could not be had, as when the network was down.
struct Failed {
    wait: f64,
    /// When it may be asked for again.
    due: f64,
}

#[derive(Default)]
pub struct Gallery {
    /// The video playing in the viewer, if any.
    pub video: Option<Showing>,
    textures: HashMap<Key, TextureHandle>,
    order: [VecDeque<Key>; 3],
    failed: HashMap<Key, Failed>,
    /// The time as last told, in seconds.
    now: f64,
    wanted: RefCell<Vec<Key>>,
    /// The newest picture of each photo, whatever its edits.
    latest: HashMap<(usize, PathBuf), Key>,
    /// Pictures of each kind asked for this frame, and in the last one.
    asked: [Cell<usize>; 3],
    drawn: [Cell<usize>; 3],
}

impl Gallery {
    /// The picture for `key`, noting that it is wanted when missing. Until
    /// it arrives, the newest picture of the same photo stands in.
    pub fn get(&self, key: &Key) -> Option<&TextureHandle> {
        if let Some(asked) = self.asked.get(key.kind()) {
            asked.set(asked.get() + 1);
        }
        self.want(key);
        self.textures.get(key).or_else(|| {
            let (kind, path) = key.photo()?;
            self.textures.get(self.latest.get(&(kind, path.to_path_buf()))?)
        })
    }

    /// Notes that `key` will be wanted soon, unless it is here or failed a
    /// moment ago.
    pub fn want(&self, key: &Key) {
        let is_due = |failed: &Failed| self.now >= failed.due;
        if !self.textures.contains_key(key) && self.failed.get(key).is_none_or(is_due) {
            self.wanted.borrow_mut().push(key.clone());
        }
    }

    /// Takes in the time in seconds, once a frame.
    pub const fn tell_time(&mut self, now: f64) {
        self.now = now;
    }

    /// How many seconds until a picture that failed may be asked for again.
    #[must_use]
    pub fn until_again(&self) -> Option<f64> {
        let waits = self.failed.values().map(|failed| failed.due - self.now);
        waits.filter(|wait| *wait > 0.0).min_by(f64::total_cmp)
    }

    /// The picture for exactly `key` if it is here, without asking for it.
    pub fn here(&self, key: &Key) -> Option<&TextureHandle> {
        self.textures.get(key)
    }

    /// Whether the picture for exactly `key` is here.
    pub fn holds(&self, key: &Key) -> bool {
        self.textures.contains_key(key)
    }

    pub fn has_failed(&self, key: &Key) -> bool {
        self.failed.contains_key(key)
    }

    /// What was wanted this frame; called once a frame, which also starts
    /// counting the next one.
    pub fn take_wanted(&self) -> Vec<Key> {
        for (asked, drawn) in self.asked.iter().zip(&self.drawn) {
            drawn.set(asked.replace(0));
        }
        std::mem::take(&mut *self.wanted.borrow_mut())
    }

    fn keep(&self, kind: usize) -> usize {
        let drawn = self.drawn.get(kind).map_or(0, Cell::get);
        KEEP.get(kind).copied().unwrap_or_default().max(2 * drawn)
    }

    pub fn insert(&mut self, key: Key, texture: TextureHandle) {
        let keep = self.keep(key.kind());
        let Some(order) = self.order.get_mut(key.kind()) else { return };
        order.push_back(key.clone());
        if order.len() > keep
            && let Some(oldest) = order.pop_front()
        {
            self.textures.remove(&oldest);
            self.forget_latest(&oldest);
        }
        if let Some((kind, path)) = key.photo() {
            self.latest.insert((kind, path.to_path_buf()), key.clone());
        }
        self.failed.remove(&key);
        self.textures.insert(key, texture);
    }

    /// Forgets `oldest` as its photo's latest picture, if it is.
    fn forget_latest(&mut self, oldest: &Key) {
        let Some((kind, path)) = oldest.photo() else { return };
        let place = (kind, path.to_path_buf());
        if self.latest.get(&place) == Some(oldest) {
            self.latest.remove(&place);
        }
    }

    /// Notes that a picture could not be had, to ask for it again later.
    pub fn fail(&mut self, key: Key) {
        let before = self.failed.get(&key);
        let wait = before.map_or(AGAIN, |failed| (failed.wait * 2.0).min(AT_MOST));
        self.failed.insert(key, Failed { wait, due: self.now + wait });
    }

    /// Forgets every picture of a photo, as when the screen's colours
    /// change.
    pub fn forget_photos(&mut self) {
        let [thumbs, full, _] = &mut self.order;
        for key in thumbs.drain(..).chain(full.drain(..)) {
            self.textures.remove(&key);
        }
        self.latest.clear();
        self.failed.retain(|key, _| key.kind() == 2);
    }

    /// Forgets every map tile, as when the tile server changes.
    pub fn forget_tiles(&mut self) {
        for key in std::mem::take(&mut self.order[2]) {
            self.textures.remove(&key);
        }
        self.failed.retain(|key, _| key.kind() != 2);
    }

    pub fn len(&self) -> usize {
        self.textures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, ColorImage, TextureOptions};

    use super::*;

    fn texture(ctx: &egui::Context) -> TextureHandle {
        ctx.load_texture(
            "t",
            ColorImage::filled([1, 1], egui::Color32::RED),
            TextureOptions::LINEAR,
        )
    }

    #[test]
    fn missing_pictures_are_wanted_once_per_frame_and_failures_after_a_while() {
        let mut gallery = Gallery::default();
        let tile = Key::Tile(TileKey { z: 1, x: 0, y: 0 });
        assert!(gallery.get(&tile).is_none());
        assert_eq!(gallery.take_wanted(), std::slice::from_ref(&tile));
        assert_eq!(gallery.take_wanted(), Vec::<Key>::new());
        gallery.fail(tile.clone());
        assert_eq!(gallery.until_again(), Some(AGAIN));
        assert!(gallery.get(&tile).is_none() && gallery.has_failed(&tile));
        assert_eq!(gallery.take_wanted(), Vec::<Key>::new());
        gallery.tell_time(AGAIN);
        assert_eq!(gallery.until_again(), None, "it may be asked for now");
        assert!(gallery.get(&tile).is_none() && gallery.has_failed(&tile));
        assert_eq!(gallery.take_wanted(), std::slice::from_ref(&tile));
        gallery.fail(tile.clone());
        assert_eq!(gallery.until_again(), Some(2.0 * AGAIN), "waiting longer each time");
        gallery.insert(tile.clone(), texture(&egui::Context::default()));
        assert!(!gallery.has_failed(&tile) && gallery.holds(&tile));
        gallery.fail(tile.clone());
        let (path, content) = ("a.jpg".into(), ContentHash::from_bytes([0; 32]));
        let photo = Key::Thumb { path, content, develop: Develop::default() };
        gallery.fail(photo.clone());
        gallery.forget_photos();
        assert!(!gallery.has_failed(&photo) && gallery.has_failed(&tile), "only the photos");
        gallery.forget_tiles();
        assert!(!gallery.has_failed(&tile));
    }

    #[test]
    fn old_pictures_make_way_for_new_ones() {
        let ctx = egui::Context::default();
        let mut gallery = Gallery::default();
        for at in 0..=KEEP[1] {
            let key = Key::Full {
                path: format!("{at}.jpg").into(),
                content: ContentHash::from_bytes([0; 32]),
                develop: Develop::default(),
            };
            gallery.insert(key, texture(&ctx));
        }
        assert_eq!(gallery.len(), KEEP[1]);
        gallery.insert(Key::Tile(TileKey { z: 1, x: 0, y: 0 }), texture(&ctx));
        gallery.forget_tiles();
        assert_eq!(gallery.len(), KEEP[1]);
        assert!(!gallery.is_empty());
    }

    #[test]
    fn an_edited_photo_shows_its_last_picture_until_the_new_one_arrives() {
        let ctx = egui::Context::default();
        let mut gallery = Gallery::default();
        let content = ContentHash::from_bytes([1; 32]);
        let plain = Key::Thumb { path: "a.jpg".into(), content, develop: Develop::default() };
        let grey = Develop { saturation: -100, ..Develop::default() };
        let edited = Key::Thumb { path: "a.jpg".into(), content, develop: grey };
        assert!(gallery.get(&edited).is_none());
        gallery.insert(plain, texture(&ctx));
        assert!(
            gallery.get(&edited).is_some() && !gallery.holds(&edited),
            "the plain one stands in"
        );
        assert_eq!(gallery.take_wanted().last(), Some(&edited), "while the edit is wanted");
        let other = Key::Full { path: "a.jpg".into(), content, develop: Develop::default() };
        assert!(gallery.get(&other).is_none(), "thumbnails do not stand in for full pictures");
        crowd_out(&mut gallery, &ctx);
        assert!(gallery.get(&edited).is_none(), "gone once evicted");
    }

    #[test]
    fn as_many_are_kept_as_a_big_screen_draws() {
        let ctx = egui::Context::default();
        let mut gallery = Gallery::default();
        let thumb = |at: usize| Key::Thumb {
            path: format!("{at}.jpg").into(),
            content: ContentHash::from_bytes([2; 32]),
            develop: Develop::default(),
        };
        for at in 0..KEEP[0] {
            assert!(gallery.get(&thumb(at)).is_none());
        }
        assert_eq!(gallery.take_wanted().len(), KEEP[0]);
        for at in 0..3 * KEEP[0] {
            gallery.insert(thumb(at), texture(&ctx));
        }
        assert_eq!(gallery.len(), 2 * KEEP[0], "twice what one frame drew");
        drop(gallery.take_wanted());
        gallery.insert(thumb(0), texture(&ctx));
        assert_eq!(gallery.len(), 2 * KEEP[0], "it shrinks back one picture at a time");
    }

    fn crowd_out(gallery: &mut Gallery, ctx: &egui::Context) {
        let content = ContentHash::from_bytes([1; 32]);
        for at in 0..KEEP[0] {
            let path = format!("{at}.jpg").into();
            gallery.insert(Key::Thumb { path, content, develop: Develop::default() }, texture(ctx));
        }
    }
}
