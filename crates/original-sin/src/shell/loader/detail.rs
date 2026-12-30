//! The photo at its own size, in square pieces, for looking at it closely.
//!
//! One worker of their own makes them all: the first takes the photo's whole
//! decoding and editing, the others next to nothing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use image::{DynamicImage, RgbaImage};
use sin_catalog::Develop;
use sin_core::ContentHash;
use sin_imaging::{develop, picture};

use super::queue::Queue;
use super::{Job, Shared, To, finish};
use crate::gallery::{Key, Look, PART_MARGIN, PART_SIDE};

/// How long a photo is held at its own size after the last piece of it was
/// asked for: it takes much memory.
const HELD: Duration = Duration::from_secs(20);
/// How long to wait for more when none is held: any time will do.
const IDLE: Duration = Duration::from_secs(3600);

/// The photo last looked at closely.
#[derive(Default)]
struct Closely {
    decoded: Option<((PathBuf, ContentHash), Arc<DynamicImage>)>,
    drawn: Option<(Look, Arc<DynamicImage>)>,
}

/// Makes the pieces asked for, newest first, until no one takes them.
pub(super) fn work(shared: &Shared, to: To<'_>) {
    let mut closely = Closely::default();
    while closely.answer(shared, to) {}
}

/// The newest piece asked for, or nothing once none has been for so long.
fn next(shared: &Shared, wait: Duration) -> Option<Job> {
    let is_idle = |queue: &mut Queue| queue.parts.is_empty();
    let waited = shared.ready.wait_timeout_while(shared.line(), wait, is_idle);
    waited.unwrap_or_else(PoisonError::into_inner).0.parts.pop()
}

/// The square in this column and row of a photo of this size, with some of
/// what is round it: left, top, width and height.
fn square((column, row): (u32, u32), (width, height): (u32, u32)) -> Option<[u32; 4]> {
    let from = |at: u32| (at * PART_SIDE).saturating_sub(PART_MARGIN);
    let to = |at: u32, end: u32| ((at + 1) * PART_SIDE + PART_MARGIN).min(end);
    let across = to(column, width).checked_sub(from(column))?;
    let down = to(row, height).checked_sub(from(row))?;
    Some([from(column), from(row), across, down])
}

impl Closely {
    /// Waits for the next piece asked for, and makes it; false once no one
    /// takes it.
    fn answer(&mut self, shared: &Shared, to: To<'_>) -> bool {
        let wait = if self.decoded.is_some() { HELD } else { IDLE };
        let Some(job) = next(shared, wait) else {
            *self = Self::default();
            return true;
        };
        let piece = self.piece(&job, shared.cache.as_deref());
        finish(shared, (&job.key, piece), to)
    }

    fn piece(&mut self, job: &Job, cache: Option<&Path>) -> Option<RgbaImage> {
        let Key::Part(look, at) = &job.key else { return None };
        let whole = self.drawn(look, (job.root.as_deref()?, cache))?;
        let [left, top, width, height] = square(*at, (whole.width(), whole.height()))?;
        Some(whole.crop_imm(left, top, width, height).into_rgba8())
    }

    /// The whole photo with its edits.
    fn drawn(
        &mut self,
        look: &Look,
        (root, cache): (&Path, Option<&Path>),
    ) -> Option<Arc<DynamicImage>> {
        if self.drawn.as_ref().is_none_or(|(of, _)| of != look) {
            self.drawn = None;
            let camera = self.decoded(look, (root, cache))?;
            self.drawn = Some((look.clone(), edited(camera, &look.develop)));
        }
        self.drawn.as_ref().map(|(_, drawn)| Arc::clone(drawn))
    }

    fn decoded(
        &mut self,
        look: &Look,
        (root, cache): (&Path, Option<&Path>),
    ) -> Option<Arc<DynamicImage>> {
        let photo = (look.path.clone(), look.content);
        if self.decoded.as_ref().is_none_or(|(of, _)| *of != photo) {
            self.decoded = None;
            let kept = (look.content, cache);
            let camera = picture::base_or_kept((root, &look.path), kept, u32::MAX)?;
            self.decoded = Some((photo, Arc::new(camera)));
        }
        self.decoded.as_ref().map(|(_, camera)| Arc::clone(camera))
    }
}

/// The photo with these edits: itself, if there are none.
fn edited(camera: Arc<DynamicImage>, recipe: &Develop) -> Arc<DynamicImage> {
    if recipe.is_untouched() {
        return camera;
    }
    Arc::new(develop::developed(&camera, recipe, None).into())
}
