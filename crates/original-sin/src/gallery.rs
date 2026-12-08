//! Pictures on the GPU: thumbnails, the photo in the viewer and map tiles.
//! Views ask for what they draw; what is missing is noted, loaded in the
//! background by the shell and drawn on a later frame.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use eframe::egui::TextureHandle;
use sin_catalog::Entry;
use sin_catalog::map::TileKey;
use sin_core::ContentHash;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Thumb { path: PathBuf, content: ContentHash },
    Full { path: PathBuf, content: ContentHash },
    Tile(TileKey),
}

impl Key {
    pub fn thumb(entry: &Entry) -> Self {
        Self::Thumb { path: entry.path().to_path_buf(), content: entry.facts.content }
    }

    pub fn full(entry: &Entry) -> Self {
        Self::Full { path: entry.path().to_path_buf(), content: entry.facts.content }
    }

    const fn kind(&self) -> usize {
        match self {
            Self::Thumb { .. } => 0,
            Self::Full { .. } => 1,
            Self::Tile(_) => 2,
        }
    }
}

/// How many pictures of each kind stay in memory.
/// Full pictures: four compared, the two either side, and two to spare.
const KEEP: [usize; 3] = [600, 8, 400];

#[derive(Default)]
pub struct Gallery {
    textures: HashMap<Key, TextureHandle>,
    order: [VecDeque<Key>; 3],
    failed: HashSet<Key>,
    wanted: RefCell<Vec<Key>>,
}

impl Gallery {
    /// The picture for `key`, or `None` after noting that it is wanted.
    pub fn get(&self, key: &Key) -> Option<&TextureHandle> {
        self.want(key);
        self.textures.get(key)
    }

    /// Notes that `key` will be wanted soon, unless it is here or failed.
    pub fn want(&self, key: &Key) {
        if !self.textures.contains_key(key) && !self.failed.contains(key) {
            self.wanted.borrow_mut().push(key.clone());
        }
    }

    pub fn has_failed(&self, key: &Key) -> bool {
        self.failed.contains(key)
    }

    pub fn take_wanted(&self) -> Vec<Key> {
        std::mem::take(&mut *self.wanted.borrow_mut())
    }

    pub fn insert(&mut self, key: Key, texture: TextureHandle) {
        let order = &mut self.order[key.kind()];
        order.push_back(key.clone());
        if order.len() > KEEP[key.kind()]
            && let Some(oldest) = order.pop_front()
        {
            self.textures.remove(&oldest);
        }
        self.textures.insert(key, texture);
    }

    pub fn fail(&mut self, key: Key) {
        self.failed.insert(key);
    }

    /// Forgets every map tile, as when the tile server changes.
    pub fn forget_tiles(&mut self) {
        for key in self.order[2].drain(..) {
            self.textures.remove(&key);
        }
        self.failed.retain(|key| key.kind() != 2);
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
    fn missing_pictures_are_wanted_once_per_frame_and_failures_never() {
        let mut gallery = Gallery::default();
        let tile = Key::Tile(TileKey { z: 1, x: 0, y: 0 });
        assert!(gallery.get(&tile).is_none());
        assert_eq!(gallery.take_wanted(), std::slice::from_ref(&tile));
        assert!(gallery.take_wanted().is_empty());
        gallery.fail(tile.clone());
        assert!(gallery.get(&tile).is_none() && gallery.has_failed(&tile));
        assert!(gallery.take_wanted().is_empty());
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
            };
            gallery.insert(key, texture(&ctx));
        }
        assert_eq!(gallery.len(), KEEP[1]);
        gallery.insert(Key::Tile(TileKey { z: 1, x: 0, y: 0 }), texture(&ctx));
        gallery.forget_tiles();
        assert_eq!(gallery.len(), KEEP[1]);
        assert!(!gallery.is_empty());
    }
}
