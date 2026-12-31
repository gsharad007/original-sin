//! Pictures on the GPU: thumbnails, the photo in the viewer and map tiles.
//!
//! Views ask for what they draw; what is missing is noted, loaded in the
//! background by the shell and drawn on a later frame. Photos are keyed by
//! their edits too, and while an edited picture loads the last one of the
//! same photo stands in, so editing never flashes an empty frame.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use eframe::egui::TextureHandle;
use sin_catalog::Entry;

mod key;
pub(crate) use key::{Key, Look};
use sin_imaging::develop::Part;

/// How many pictures of each kind stay in memory at least: twice as many
/// are kept as the last frame drew, so small thumbnails on a big screen
/// never push each other out. Full pictures: four compared, the two either
/// side, and two to spare. Pieces of a photo: a screenful. Large thumbnails
/// take four times the memory of small ones.
const KEEP: [usize; 5] = [600, 8, 400, 24, 150];
/// The most full pictures kept of one photo, or of one part of it, so that
/// the many a moving slider makes leave the others alone.
const KEEP_OF_ONE: usize = 2;

/// The shares of its full size a photo is drawn at while its edits change,
/// in eighths: few, so that its sharpness does not flicker.
const SHARES: [u32; 5] = [8, 6, 4, 3, 2];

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
    order: [VecDeque<Key>; 5],
    failed: HashMap<Key, Failed>,
    /// The time as last told, in seconds.
    now: f64,
    /// How many pixels of an edited photo a millisecond draws, and how many
    /// of a part of it at its own size.
    pace: [Option<u32>; 2],
    wanted: RefCell<Vec<Key>>,
    /// The newest picture of each photo, whatever its edits.
    latest: HashMap<(bool, PathBuf), Key>,
    /// Pictures of each kind asked for this frame, and in the last one.
    asked: [Cell<usize>; 5],
    drawn: [Cell<usize>; 5],
}

impl Gallery {
    /// The picture for `key`, noting that it is wanted when missing. Until
    /// it arrives, the newest picture of the same photo stands in.
    pub fn get(&self, key: &Key) -> Option<&TextureHandle> {
        if let Some(asked) = self.asked.get(key.kind()) {
            asked.set(asked.get() + 1);
        }
        self.want(key);
        self.here(key).or_else(|| Some(self.newest(key)?.1))
    }

    /// As [`Self::get`], with what the picture is really of.
    pub fn get_with_key(&self, key: &Key) -> Option<(&Key, &TextureHandle)> {
        self.get(key)?;
        self.textures.get_key_value(key).or_else(|| self.newest(key))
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

    /// Takes in how many pixels of an edited photo were last drawn in a
    /// millisecond, and how many of a part of one, if any were.
    pub const fn tell_pace(&mut self, pace: [Option<u32>; 2]) {
        self.pace = pace;
    }

    /// Whether this part of a photo can be drawn at its own size within
    /// `budget` milliseconds, going by the last one.
    #[must_use]
    pub fn has_time_for(&self, part: Part, budget: Option<u32>) -> bool {
        let ([_, Some(pace)], Some(budget)) = (self.pace, budget) else { return true };
        let pixels = u64::from(part.size.0) * u64::from(part.size.1);
        pixels <= u64::from(pace) * u64::from(budget)
    }

    /// How long a side a picture of `side` is drawn at to be there within
    /// `budget` milliseconds, going by the last one: all of it, or a
    /// smaller share of it.
    #[must_use]
    pub fn draft_side(&self, side: u32, budget: Option<u32>) -> u32 {
        let ([Some(pace), _], Some(budget)) = (self.pace, budget) else { return side };
        let within = |side: &u32| u64::from(*side).pow(2) <= u64::from(pace) * u64::from(budget);
        let [_, .., least] = SHARES;
        let shares = SHARES.map(|eighths| side * eighths / 8);
        shares.into_iter().find(within).unwrap_or(side * least / 8)
    }

    /// How many seconds until a picture that failed may be asked for again.
    #[must_use]
    pub fn until_again(&self) -> Option<f64> {
        let waits = self.failed.values().map(|failed| failed.due - self.now);
        waits.filter(|wait| *wait > 0.0).min_by(f64::total_cmp)
    }

    /// The photo's thumbnail to draw so many pixels across. While there is
    /// none, the small one, which is sooner here, is wanted too.
    pub fn thumb(&self, entry: &Entry, across: f32) -> Option<&TextureHandle> {
        let key = Key::thumb_for(entry, across);
        let texture = self.get(&key);
        if texture.is_none() && key.is_large_thumb() {
            self.want(&Key::thumb(entry));
        }
        texture
    }

    /// The newest picture of this photo, as small or as whole as this one,
    /// and what it is of, without asking for any.
    #[must_use]
    pub fn newest(&self, key: &Key) -> Option<(&Key, &TextureHandle)> {
        let (whole, path) = key.photo()?;
        self.textures.get_key_value(self.latest.get(&(whole, path.to_path_buf()))?)
    }

    /// A picture that has all of this part of a photo at its own size: with
    /// these edits, or else the newest with others that leave the photo in
    /// the same shape. Asks for none.
    #[must_use]
    pub fn covering(&self, look: &Look, part: Part) -> Option<(&Key, &TextureHandle)> {
        let [.., parts, _] = &self.order;
        let covers = |key: &&Key| matches!(key, Key::Part(other, there) if there.holds(part) && other.is_shaped_as(look));
        let mut newest = parts.iter().rev().filter(covers).peekable();
        let any = newest.peek().copied();
        let key = newest.find(|key| key.look() == Some(look)).or(any)?;
        self.textures.get_key_value(key)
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
        let spare = if order.len() > keep { order.pop_front() } else { one_too_many(order, &key) };
        if let Some(spare) = spare {
            self.textures.remove(&spare);
            self.forget_latest(&spare);
        }
        if let Some((whole, path)) = key.photo() {
            self.latest.insert((whole, path.to_path_buf()), key.clone());
        }
        self.failed.remove(&key);
        self.textures.insert(key, texture);
    }

    /// Forgets `oldest` as its photo's latest picture, if it is.
    fn forget_latest(&mut self, oldest: &Key) {
        let Some((whole, path)) = oldest.photo() else { return };
        let place = (whole, path.to_path_buf());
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
        let tiles = std::mem::take(&mut self.order[2]);
        for key in std::mem::take(&mut self.order).into_iter().flatten() {
            self.textures.remove(&key);
        }
        self.order[2] = tiles;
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

/// The oldest picture of as much of this one's photo, if there are too many.
fn one_too_many(order: &mut VecDeque<Key>, key: &Key) -> Option<Key> {
    let of_it = |other: &Key| key.is_alike(other);
    let too_many = order.iter().filter(|other| of_it(other)).count() > KEEP_OF_ONE;
    let oldest = order.iter().position(of_it).filter(|_| too_many)?;
    order.remove(oldest)
}

#[cfg(test)]
mod tests;
