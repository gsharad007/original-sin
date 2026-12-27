//! The versions of photos and videos that Google Photos edited, and the
//! originals they were made from.

use std::collections::HashMap;

use crate::facts::Facts;
use crate::moment::UtcSecond;

/// What Google adds to the name of an edited version.
const MARK: &str = "-edited";

/// The edited versions of an import that have an original there, each with
/// where its originals are.
#[derive(Clone, Debug, Default)]
pub struct Edited(Vec<(usize, Vec<usize>)>);

impl Edited {
    /// Those among the files of a `takeout`, in its order. An original is of the same name,
    /// time and kind, and looks like its edited version: one cropped or
    /// changed until it looks different stands for itself.
    #[must_use]
    pub fn of(takeout: &[Facts]) -> Self {
        let (edited, plain): (Vec<_>, Vec<_>) =
            takeout.iter().enumerate().partition(|(_, facts)| facts.is_edited());
        let mut shots = Shots::new();
        for (at, facts) in plain.into_iter().filter(|_| !edited.is_empty()) {
            shots.entry(shot(facts)).or_default().push((at, facts));
        }
        let found = edited.into_iter().map(|(at, facts)| (at, same_shot(facts, &shots)));
        Self(found.filter(|(_, originals)| !originals.is_empty()).collect())
    }

    /// Each edited version's place among the files, with its originals'.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &[usize])> {
        self.0.iter().map(|(at, originals)| (*at, originals.as_slice()))
    }

    /// Where the originals of the file at `at` are; none if it has none.
    #[must_use]
    pub fn originals_of(&self, at: usize) -> &[usize] {
        let found = self.0.binary_search_by_key(&at, |(edited, _)| *edited).ok();
        found.and_then(|found| self.0.get(found)).map_or(&[], |(_, originals)| originals)
    }
}

/// The files that are no edited versions, with their places, by their shots.
type Shots<'a> = HashMap<(String, Option<UtcSecond>), Vec<(usize, &'a Facts)>>;

fn same_shot(edited: &Facts, shots: &Shots<'_>) -> Vec<usize> {
    let same =
        shots.get(&shot(edited)).filter(|_| edited.taken_utc().is_some()).into_iter().flatten();
    same.filter(|(_, plain)| is_version_of(edited, plain)).map(|(at, _)| *at).collect()
}

/// The name of the original and when it was taken, which both versions share.
fn shot(facts: &Facts) -> (String, Option<UtcSecond>) {
    let stem = facts.path().file_stem().unwrap_or_default().to_string_lossy();
    (stem.replace(MARK, "").to_lowercase(), facts.taken_utc())
}

/// Whether the two are of one kind and look alike, as far as is known.
fn is_version_of(edited: &Facts, original: &Facts) -> bool {
    let looks = edited.visual.zip(original.visual).map(|(one, other)| one.looks_like(other));
    edited.kind == original.kind && looks.unwrap_or_else(|| edited.has_compatible_shape(original))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::MediaKind;
    use crate::hash::{ContentHash, VisualHash};
    use crate::shape::Dimensions;

    fn file(name: &str) -> Facts {
        let kind = MediaKind::from_extension(name.rsplit_once('.').expect("one").1).expect("one");
        let mut facts = Facts::bare(name.into(), kind, ContentHash::from_bytes([1; 32]));
        facts.utc = Some(UtcSecond::from_unix(1_710_000_000));
        facts
    }

    fn pairs(files: &[Facts]) -> Vec<(usize, Vec<usize>)> {
        Edited::of(files).iter().map(|(at, originals)| (at, originals.to_vec())).collect()
    }

    #[test]
    fn a_photo_is_no_edited_version_of_a_clip_nor_a_clip_of_a_photo() {
        let files = ["x.mp4", "x-edited.jpg", "y.jpg", "y-edited.mp4"].map(file);
        assert_eq!(pairs(&files), []);
        let files = ["x.mp4", "x-edited.jpg", "X.HEIC", "x-edited.mp4"].map(file);
        assert_eq!(pairs(&files), [(1, vec![2]), (3, vec![0])]);
        let edited = Edited::of(&files);
        let originals = [0, 1, 2, 3, 4].map(|at| edited.originals_of(at).to_vec());
        assert_eq!(originals, [vec![], vec![2], vec![], vec![0], vec![]]);
    }

    #[test]
    fn a_version_that_looks_different_stands_for_itself() {
        let mut files = ["x.jpg", "x-edited.jpg"].map(file);
        files[0].visual = Some(VisualHash::from_bits(0));
        files[1].visual = Some(VisualHash::from_bits(1));
        assert_eq!(pairs(&files), [(1, vec![0])]);
        files[1].visual = Some(VisualHash::from_bits(u64::MAX));
        assert_eq!(pairs(&files), []);
    }

    #[test]
    fn where_looks_are_not_known_a_cropped_version_is_told_by_its_shape() {
        let mut files = ["x.jpg", "x-edited.jpg"].map(file);
        files[0].shape = Dimensions::try_new(400, 300);
        files[1].shape = Dimensions::try_new(800, 600);
        assert_eq!(pairs(&files), [(1, vec![0])]);
        files[1].shape = Dimensions::try_new(300, 300);
        assert_eq!(pairs(&files), []);
    }

    #[test]
    fn a_version_of_an_unknown_time_or_another_has_no_original() {
        let mut files = ["x.jpg", "x-edited.jpg"].map(file);
        files[1].utc = Some(UtcSecond::from_unix(5));
        assert_eq!(pairs(&files), []);
        files = files.map(|facts| Facts { utc: None, ..facts });
        assert_eq!(pairs(&files), []);
    }
}
