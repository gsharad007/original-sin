//! The last few photos decoded, and scaled down to what the screen last
//! showed of them, so that moving an edit slider redraws at once.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use image::DynamicImage;
use sin_cast::pixel_count;
use sin_core::ContentHash;
use sin_imaging::{develop, scale};

use crate::gallery::Look;

/// The most memory decoded photos take, past the newest of them.
const DECODED_BYTES: usize = 384 << 20;
/// How many photos stay scaled down: the one on screen, at the size it is
/// drawn while its edits change too, those compared with it and those either
/// side.
const SCALED: usize = 7;

/// A photo is decoded no smaller than this, and at steps of so many pixels, so
/// that a window made a little larger does not have it decoded again.
const LEAST_SIDE: u32 = 2048;
const STEP: u32 = 1024;

struct Base {
    photo: (PathBuf, ContentHash),
    /// How many pixels across were asked for: a photo decoded shorter is all
    /// there is of it.
    side: u32,
    picture: Arc<DynamicImage>,
}

impl Base {
    fn of(look: &Look, side: u32, picture: &Arc<DynamicImage>) -> Self {
        Self { photo: (look.path.clone(), look.content), side, picture: Arc::clone(picture) }
    }

    fn is_of(&self, look: &Look) -> bool {
        self.photo.0 == look.path && self.photo.1 == look.content
    }
}

/// Pictures of photos, the newest last.
#[derive(Default)]
struct Held(Mutex<VecDeque<Base>>);

impl Held {
    fn find(&self, is_it: impl Fn(&Base) -> bool) -> Option<Arc<DynamicImage>> {
        self.lock().iter().find(|base| is_it(base)).map(|base| Arc::clone(&base.picture))
    }

    /// Adds one more, then lets go of the oldest while there are too many,
    /// but not of the newest.
    fn add(&self, more: Base, is_too_much: impl Fn(&VecDeque<Base>) -> bool) {
        make_room(&mut self.lock(), more, is_too_much);
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<Base>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Default)]
pub(super) struct Bases {
    decoded: Held,
    scaled: Held,
}

impl Bases {
    /// The camera picture just as big as its edits need to fill `side`,
    /// decoded by `decode` unless it is here.
    pub(super) fn fitted(
        &self,
        (look, side): (&Look, u32),
        decode: impl FnOnce(u32) -> Option<DynamicImage>,
    ) -> Option<Arc<DynamicImage>> {
        let whole = self.decoded((look, side), decode)?;
        let own = (whole.width(), whole.height());
        let Some(needed) = develop::needed(own, &look.develop, side) else { return Some(whole) };
        self.scaled.find(|base| base.is_of(look) && base.side == needed).or_else(|| {
            let picture = Arc::new(scale::fitted(&whole, needed)?);
            self.scaled.add(Base::of(look, needed, &picture), |held| held.len() > SCALED);
            Some(picture)
        })
    }

    /// The photo decoded big enough to show `side` of what its edits leave.
    fn decoded(
        &self,
        (look, side): (&Look, u32),
        decode: impl FnOnce(u32) -> Option<DynamicImage>,
    ) -> Option<Arc<DynamicImage>> {
        let side = source_side(look, side).max(LEAST_SIDE).next_multiple_of(STEP);
        let kept = self.decoded.find(|base| base.is_of(look) && base.side >= side);
        kept.or_else(|| Some(self.keep((look, side), decode(side)?)))
    }

    fn keep(&self, (look, side): (&Look, u32), picture: DynamicImage) -> Arc<DynamicImage> {
        let picture = Arc::new(picture);
        // WHY: only a small copy of a photo whose disk is away can be had
        if look.path.is_relative() || look.path.exists() {
            self.decoded.lock().retain(|base| !base.is_of(look));
            self.decoded.add(Base::of(look, side, &picture), |held| bytes(held) > DECODED_BYTES);
        }
        picture
    }
}

fn make_room(held: &mut VecDeque<Base>, more: Base, is_too_much: impl Fn(&VecDeque<Base>) -> bool) {
    held.push_back(more);
    while held.len() > 1 && is_too_much(held) {
        held.pop_front();
    }
}

fn bytes(held: &VecDeque<Base>) -> usize {
    held.iter().map(|base| base.picture.as_bytes().len()).sum()
}

/// How many pixels across the camera picture need be for what its edits
/// leave of it to fill `side`, for a photo up to twice as long as it is wide
/// or high.
fn source_side(look: &Look, side: u32) -> u32 {
    let mapping = look.develop.mapping(2.0, 1.0);
    let [left, top, right, bottom] = mapping.crop();
    let least = (right - left).min(bottom - top).max(0.01);
    pixel_count(f64::from(side) * mapping.zoom() / least)
}
