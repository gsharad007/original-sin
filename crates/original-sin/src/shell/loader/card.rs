//! The graphics card, when there is one worth using, draws the edited
//! photo in the viewer from a copy kept on it, so each move of a slider
//! costs one draw instead of the CPU working through every pixel.
//!
//! A card is used only where it is faster. The first time each kind of
//! edit is drawn, it is drawn both ways and timed, and from then on the
//! faster way draws it. The CPU also draws when there is no card, for
//! untouched photos and for red-eye.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use image::{DynamicImage, GenericImageView as _, RgbaImage};
use sin_catalog::Develop;
use sin_core::ContentHash;
use sin_gpu::{Gpu, Photo};
use sin_imaging::develop;

use super::gate::Gate;

/// How many photos stay on the card: as many as stay decoded.
const KEPT: usize = 3;
/// The most of the card's memory photos kept on it take, past the one in
/// view: a card built into the processor shares the computer's memory.
const KEPT_BYTES: u64 = 768 << 20;

type Kept = ((PathBuf, ContentHash, u32), Arc<Photo>);

/// Whether the card drew faster, for each [`kind`] of edit.
type Winners = [Option<bool>; 4];

/// Which kind of edit this is for a photo of this size: without or with
/// sharpening, which asks far more of a card than of the CPU, and with each
/// pixel as it was or, when the photo is turned or bent, blended from its
/// neighbours, which asks more of the CPU.
fn kind(recipe: &Develop, size: (u32, u32)) -> usize {
    usize::from(recipe.sharpen > 0) + 2 * usize::from(recipe.cropped(size).is_none())
}

#[derive(Default)]
pub(super) struct Card {
    gpu: OnceLock<Option<Gpu>>,
    photos: Mutex<VecDeque<Kept>>,
    winners: Mutex<Winners>,
    /// Shut as the app exits: exiting takes the driver's libraries apart.
    gate: Gate,
}

/// Which cards the `SIN_GPU` setting allows: none ("off"), any, software
/// renderers too ("any"), or else only real graphics cards.
pub(super) fn allowed(setting: Option<&str>) -> Option<bool> {
    match setting {
        Some("off") => None,
        Some("any") => Some(true),
        _ => Some(false),
    }
}

impl Card {
    /// Looks for a card, once; `software` as [`allowed`] gives it.
    pub(super) fn find(&self, software: Option<bool>) {
        if let Some(_inside) = self.gate.enter() {
            self.gpu.get_or_init(|| software.and_then(Gpu::find));
        }
    }

    /// Waits until the card is let go of, and leaves it alone from then on.
    pub(super) fn close(&self) {
        self.gate.shut();
    }

    /// The card in use, if one was found.
    pub(super) fn name(&self) -> Option<&str> {
        self.gpu.get()?.as_ref().map(Gpu::name)
    }

    /// The photo with its edits, fitted in a square of `side`, drawn by
    /// the card or the CPU, whichever is faster.
    pub(super) fn developed(
        &self,
        name: (&Path, ContentHash),
        base: &DynamicImage,
        recipe: &Develop,
        side: u32,
    ) -> RgbaImage {
        let cpu = || develop::developed(base, recipe, Some(side));
        let Some(gpu) = self.gpu.get().and_then(Option::as_ref) else { return cpu() };
        if recipe.is_untouched() || recipe.needs_the_cpu() {
            return cpu();
        }
        let card = || {
            let _inside = self.gate.enter()?;
            let photo = self.uploaded(gpu, name, base)?;
            develop::developed_on(gpu, &photo, base, recipe, Some(side))
        };
        let kind = kind(recipe, base.dimensions());
        let winner = self.winners().get(kind).copied().flatten();
        match winner {
            Some(true) => card().unwrap_or_else(cpu),
            Some(false) => cpu(),
            None => self.race(kind, card, cpu),
        }
    }

    /// Draws both ways and remembers which was faster. The card draws
    /// twice, so that putting the photo on it is not held against it.
    fn race(
        &self,
        kind: usize,
        card: impl Fn() -> Option<RgbaImage>,
        cpu: impl FnOnce() -> RgbaImage,
    ) -> RgbaImage {
        if card().is_none() {
            return cpu();
        }
        let (on_card, card_took) = timed(card);
        let (by_cpu, cpu_took) = timed(cpu);
        let faster = on_card.filter(|_| card_took < cpu_took);
        if let Some(winner) = self.winners().get_mut(kind) {
            *winner = Some(faster.is_some());
        }
        faster.unwrap_or(by_cpu)
    }

    /// The photo on the card, put there now unless it already is.
    fn uploaded(
        &self,
        gpu: &Gpu,
        (path, content): (&Path, ContentHash),
        base: &DynamicImage,
    ) -> Option<Arc<Photo>> {
        let name = (path.to_path_buf(), content, base.width());
        let kept = self.photos().iter().find(|(n, _)| *n == name).map(|(_, p)| Arc::clone(p));
        if kept.is_some() {
            return kept;
        }
        let photo = Arc::new(gpu.upload_picture(base)?);
        let mut photos = self.photos();
        photos.push_back((name, Arc::clone(&photo)));
        let taken = |photos: &VecDeque<Kept>| photos.iter().map(|(_, p)| p.bytes()).sum::<u64>();
        while too_many(photos.len(), taken(&photos)) {
            photos.pop_front();
        }
        drop(photos);
        Some(photo)
    }

    /// How many photos are on the card.
    #[cfg(test)]
    pub(super) fn kept(&self) -> usize {
        self.photos().len()
    }

    /// Whether the card drew faster, for each kind of edit once it has been
    /// timed.
    #[cfg(test)]
    pub(super) fn faster(&self) -> Winners {
        *self.winners()
    }

    fn photos(&self) -> MutexGuard<'_, VecDeque<Kept>> {
        self.photos.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn winners(&self) -> MutexGuard<'_, Winners> {
        self.winners.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    let start = crate::shell::clock::instant();
    let done = work();
    (done, start.elapsed())
}

/// Whether photos on the card, so many taking so much, are more than are
/// kept. The one in view is kept however much it takes.
const fn too_many(count: usize, bytes: u64) -> bool {
    count > KEPT || (count > 1 && bytes > KEPT_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_are_kept_on_the_card_by_count_and_by_size() {
        assert!(!too_many(KEPT, KEPT_BYTES) && too_many(KEPT + 1, 0));
        assert!(too_many(2, KEPT_BYTES + 1), "two deep photos from a large sensor");
        assert!(!too_many(1, u64::MAX), "the one in view stays");
    }

    fn named(n: u8) -> (&'static Path, ContentHash) {
        (Path::new("a.jpg"), ContentHash::from_bytes([n; 32]))
    }

    #[test]
    fn the_setting_chooses_which_cards_draw() {
        assert_eq!(allowed(Some("off")), None);
        assert_eq!(allowed(Some("any")), Some(true));
        assert_eq!((allowed(None), allowed(Some("on"))), (Some(false), Some(false)));
    }

    /// Every check that opens a card, one after another.
    // WHY: Windows' software renderer crashed when tests running together each opened a card
    #[test]
    fn cards_are_opened_for_each_check_in_turn() {
        each_kind_of_edit_is_timed_once_then_the_faster_way_draws();
        the_card_keeps_only_the_last_few_photos();
        super::super::tests::edits_are_timed_on_the_card_when_there_is_one();
    }

    fn each_kind_of_edit_is_timed_once_then_the_faster_way_draws() {
        let card = Card::default();
        card.find(Some(true));
        let Some(name) = card.name() else { return };
        assert_ne!(name, "");
        let base = DynamicImage::new_rgba8(8, 8);
        let tidy = Develop { straighten: 20, ..Develop::default() };
        let drawn = card.developed(named(0), &base, &tidy, 64);
        assert_eq!(drawn.dimensions(), (8, 8));
        assert_eq!(card.faster().map(|winner| winner.is_some()), [false, false, true, false]);
        let sharp = Develop { sharpen: 40, ..tidy };
        assert_eq!(card.developed(named(1), &base, &sharp, 64).dimensions(), (8, 8));
        assert_eq!(card.faster().map(|winner| winner.is_some()), [false, false, true, true]);
    }

    #[test]
    fn edits_that_ask_as_much_of_the_card_are_of_one_kind() {
        let size = (300, 200);
        let bright = Develop { exposure: 9, ..Develop::default() };
        let half = sin_catalog::develop::Crop::new(0.0, 0.0, 0.5, 1.0);
        let edits = [
            Develop { crop: half, ..bright.clone() },
            Develop { sharpen: 9, ..Develop::default() },
            Develop { straighten: 9, ..bright },
            Develop { straighten: 9, sharpen: 9, ..Develop::default() },
        ];
        assert_eq!(edits.map(|edit| kind(&edit, size)), [0, 1, 2, 3]);
    }

    fn the_card_keeps_only_the_last_few_photos() {
        let card = Card::default();
        card.find(Some(true));
        if card.name().is_none() {
            return;
        }
        *card.winners() = [Some(true); 4];
        let base = DynamicImage::new_rgba8(8, 8);
        let tidy = Develop { straighten: 20, ..Develop::default() };
        for n in 0..5 {
            assert_eq!(card.developed(named(n), &base, &tidy, 64).dimensions(), (8, 8));
        }
        let red_eye = sin_catalog::develop::Spot::new(0.5, 0.5, 0.1).into_iter().collect();
        let red_eye = Develop { red_eye, ..tidy };
        assert_eq!(card.developed(named(0), &base, &red_eye, 64).dimensions(), (8, 8));
        assert_eq!(card.kept(), KEPT, "red-eye is drawn without the card");
    }

    #[test]
    fn a_closed_card_is_not_looked_for() {
        let card = Card::default();
        card.close();
        card.find(Some(true));
        assert!(card.gpu.get().is_none() && card.gate.enter().is_none());
    }

    #[test]
    fn without_a_card_the_cpu_draws() {
        let card = Card::default();
        card.find(None);
        let base = DynamicImage::new_rgba8(4, 4);
        let bright = Develop { exposure: 30, ..Develop::default() };
        assert_eq!(card.developed(named(1), &base, &bright, 64).dimensions(), (4, 4));
        assert!(card.name().is_none() && card.kept() == 0 && card.faster() == [None; 4]);
    }
}
