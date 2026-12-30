//! Help choosing which photos to keep: how sharp each photo is, whether
//! anyone in it has their eyes shut, and which photos were taken in a
//! quick run of shots, with the best of each run.

use std::collections::BTreeMap;

use rayon::prelude::*;

use crate::Entry;
use crate::timeline::Taken;

/// Photos sharper than this look sharp; at or below it they look blurry.
///
/// Sharpness is the strongest fine detail anywhere in the photo, so a
/// sharp subject against a soft background is sharp. Sharp test photos
/// measure 41 to 99, blurred by a pixel 11 to 27, by two pixels 5 to 7.
pub const BLURRY: u16 = 12;
/// Photos taken by the same camera this many seconds or less after the
/// one before are one burst.
pub const BURST_GAP: i64 = 2;
/// The fewest runs of shots worth looking at on another core.
const BURST_RUNS: usize = 64;

/// What a model on this computer judged about one photo. Kept in the
/// cache, never written to sidecars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Quality {
    /// How much fine detail the sharpest part of the photo holds.
    pub sharpness: u16,
    /// Faces big enough to judge.
    pub faces: u8,
    /// Faces of those whose eyes both look shut.
    pub eyes_closed: u8,
}

impl Quality {
    /// Whether the photo looks blurry.
    #[must_use]
    pub const fn is_blurry(self) -> bool {
        self.sharpness <= BLURRY
    }

    /// Whether someone's eyes on it look shut.
    #[must_use]
    pub const fn has_closed_eyes(self) -> bool {
        self.eyes_closed > 0
    }

    /// Better photos sort later: open eyes first, then sharpness.
    pub(crate) const fn rank(self) -> (bool, u16) {
        (!self.has_closed_eyes(), self.sharpness)
    }
}

/// Groups of photos taken one after another by the same camera, among those
/// taken at these times, each group in the order taken, the groups in the
/// order of their first photo.
pub(crate) fn bursts(entries: &[Entry], taken: &[Taken]) -> Vec<Vec<usize>> {
    let close: Vec<&[Taken]> = runs_of(taken).collect();
    let runs = close.par_iter().with_min_len(BURST_RUNS);
    let mut found: Vec<_> = runs.flat_map_iter(|shots| by_camera(entries, shots)).collect();
    found.par_sort_unstable_by_key(|run| run.first().copied());
    let places = |run: Vec<Taken>| run.into_iter().map(|(_, at)| at).collect();
    found.into_iter().map(places).collect()
}

/// The runs of two or more of these shots by one camera, each close enough
/// to the one before.
fn by_camera(entries: &[Entry], shots: &[Taken]) -> Vec<Vec<Taken>> {
    let mut by_camera: BTreeMap<&str, Vec<Taken>> = BTreeMap::new();
    for &(taken, at) in shots {
        let entry = entries.get(at).filter(|entry| !entry.is_video() && !entry.is_copy());
        if let Some(camera) = entry.and_then(Entry::camera) {
            by_camera.entry(camera).or_default().push((taken, at));
        }
    }
    by_camera.values().flat_map(|shots| runs_of(shots)).map(<[Taken]>::to_vec).collect()
}

/// The runs of two or more shots each close enough to the one before.
fn runs_of(shots: &[Taken]) -> impl Iterator<Item = &[Taken]> {
    let runs = shots.chunk_by(|(before, _), (after, _)| after - before <= BURST_GAP);
    runs.filter(|run| run.len() > 1)
}

/// The best photo of a burst: eyes open, then sharpest, and the first taken
/// of those alike. None until all of them have been judged, but for those
/// the user rejected, which are never the best.
#[must_use]
pub fn best_of(burst: &[usize], entries: &[Entry]) -> Option<usize> {
    let judged = |&at: &usize| Some((entries.get(at)?.quality?.rank(), at));
    let is_rejected = |at: &usize| entries.get(*at).is_some_and(Entry::is_rejected);
    let ranked = burst.iter().rev().filter(|at| !is_rejected(at)).map(judged);
    let ranked: Option<Vec<_>> = ranked.collect();
    ranked?.into_iter().max_by_key(|(rank, _)| *rank).map(|(_, at)| at)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_core::{Camera, ContentHash, Facts, LocalSecond, MediaKind};

    use super::*;
    use crate::{Flag, Meta, timeline};

    fn shot(name: &str, camera: &str, second: u8) -> Entry {
        let mut facts =
            Facts::bare(PathBuf::from(name), MediaKind::Photo, ContentHash::from_bytes([0; 32]));
        facts.camera = Camera::parse(camera);
        facts.local = Some(LocalSecond::from_unix(1_714_557_600 + i64::from(second)));
        Entry::new(facts, Meta::default())
    }

    fn judged(mut entry: Entry, sharpness: u16, eyes_closed: u8) -> Entry {
        entry.quality = Some(Quality { sharpness, faces: 1, eyes_closed });
        entry
    }

    fn found(entries: &[Entry]) -> Vec<Vec<usize>> {
        bursts(entries, &timeline::of(entries))
    }

    #[test]
    fn shots_close_together_from_one_camera_are_a_burst() {
        let entries = [
            shot("a.jpg", "pixel", 0),
            shot("b.jpg", "pixel", 2),
            shot("c.jpg", "canon", 1),
            shot("d.jpg", "pixel", 9),
            shot("e.jpg", "pixel", 10),
            shot("f.jpg", "pixel", 20),
            shot("g.jpg", "canon", 30),
        ];
        assert_eq!(found(&entries), [vec![0, 1], vec![3, 4]]);
        let mut video = shot("v.mp4", "pixel", 21);
        video.facts.kind = MediaKind::Video;
        let mut undated = shot("u.jpg", "pixel", 21);
        undated.facts.local = None;
        assert_eq!(found(&[shot("f.jpg", "pixel", 20), video, undated]), Vec::<Vec<usize>>::new());
    }

    #[test]
    fn a_virtual_copy_is_no_second_shot() {
        let photo = shot("a.jpg", "pixel", 0);
        let copy = photo.copied(1, Meta::default());
        assert_eq!(found(&[photo, copy]), Vec::<Vec<usize>>::new());
    }

    fn rejected(mut entry: Entry, names: &[&str]) -> Entry {
        if names.iter().any(|name| entry.name() == *name) {
            entry.meta.flag = Flag::Rejected;
        }
        entry
    }

    #[test]
    fn the_best_of_a_burst_has_open_eyes_then_the_most_detail() {
        let entries = [
            judged(shot("a.jpg", "pixel", 0), 90, 1),
            judged(shot("b.jpg", "pixel", 1), 60, 0),
            judged(shot("c.jpg", "pixel", 2), 70, 0),
            shot("d.jpg", "pixel", 3),
        ];
        assert_eq!(best_of(&[0, 1, 2], &entries), Some(2));
        assert_eq!(best_of(&[0, 1, 2, 3], &entries), None, "one is still to be judged");
        let alike = [0, 1].map(|at| judged(shot("a.jpg", "pixel", at), 60, 0));
        assert_eq!(best_of(&[0, 1], &alike), Some(0), "the first of two alike");
        assert_eq!(best_of(&[], &entries), None);
        let entries = entries.map(|entry| rejected(entry, &["c.jpg", "d.jpg"]));
        assert_eq!(best_of(&[0, 1, 2, 3], &entries), Some(1), "the best that is not rejected");
    }

    #[test]
    fn blur_and_shut_eyes_are_told() {
        let soft = Quality { sharpness: BLURRY, faces: 2, eyes_closed: 0 };
        let blink = Quality { sharpness: BLURRY + 1, faces: 2, eyes_closed: 1 };
        assert!(soft.is_blurry() && !soft.has_closed_eyes());
        assert!(!blink.is_blurry() && blink.has_closed_eyes());
    }
}
