//! Drawing the photo in the viewer with its edits, and how fast that goes.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use image::RgbaImage;
use sin_imaging::picture;

use super::Shared;
use crate::gallery::Look;
use crate::shell::clock;

/// How many pixels of an edited photo a millisecond last drew: none before
/// the first.
#[derive(Default)]
pub(super) struct Pace(AtomicU32);

impl Pace {
    pub(super) fn last(&self) -> Option<u32> {
        Some(self.0.load(Ordering::Relaxed)).filter(|pace| *pace > 0)
    }

    /// Draws a picture, and notes how fast that went.
    pub(super) fn noted(&self, draw: impl FnOnce() -> RgbaImage) -> RgbaImage {
        let began = clock::instant();
        let drawn = draw();
        let pixels = u128::from(drawn.width()) * u128::from(drawn.height());
        let pace = pixels / began.elapsed().as_millis().max(1);
        self.0.store(u32::try_from(pace).unwrap_or(u32::MAX).max(1), Ordering::Relaxed);
        drawn
    }
}

/// The photo with its edits, no longer than `side`. Notes how fast edits
/// were drawn, for the size of the next while a slider moves.
pub(super) fn full(shared: &Shared, root: &Path, (look, side): (&Look, u32)) -> Option<RgbaImage> {
    let kept = (look.content, shared.cache.as_deref());
    let decode = |side| picture::base_or_kept((root, &look.path), kept, side);
    let base = shared.bases.fitted((look, side), decode)?;
    let draw = || shared.card.developed((&look.path, look.content), &base, &look.develop, side);
    Some(if look.develop.is_untouched() { draw() } else { shared.pace.noted(draw) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_many_pixels_are_drawn_a_millisecond_is_known_after_the_first() {
        let pace = Pace::default();
        assert_eq!(pace.last(), None);
        let slowly = || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            RgbaImage::new(4000, 100)
        };
        assert_eq!(pace.noted(slowly).dimensions(), (4000, 100));
        let last = pace.last().expect("noted");
        assert!((400..=20_000).contains(&last), "{last} pixels a millisecond");
    }
}
