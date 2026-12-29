//! What one version of a photo or video has over another.

use super::Facts;

/// A file of as many pixels is squeezed less only if it holds a tenth more.
const LESS_SQUEEZED_PERCENT: u64 = 110;

/// Something one version has and another has not, the weightiest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Merit {
    /// It is whole where the other was cut short.
    Whole,
    /// It moves where the other is still.
    Moves,
    /// It has more pixels.
    MorePixels,
    /// It says which camera took it and when, as a file does that no program
    /// has saved again without them.
    FromCamera,
    /// It holds more for as many pixels: it was compressed less.
    LessCompressed,
}

impl Merit {
    const ALL: [Self; 5] =
        [Self::Whole, Self::Moves, Self::MorePixels, Self::FromCamera, Self::LessCompressed];

    /// The merit in a few words.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Whole => "not cut short",
            Self::Moves => "with its video",
            Self::MorePixels => "more pixels",
            Self::FromCamera => "camera's details",
            Self::LessCompressed => "less compressed",
        }
    }

    fn is_had(self, one: &Facts, other: &Facts) -> bool {
        let pixels = |facts: &Facts| facts.shape.map(crate::shape::Dimensions::pixels);
        let both = || pixels(one).zip(pixels(other));
        match self {
            Self::Whole => !one.cut_short && other.cut_short,
            Self::Moves => one.clip.is_some() && other.clip.is_none(),
            Self::MorePixels => both().is_some_and(|(one, other)| one > other),
            Self::FromCamera => one.is_from_camera() && !other.is_from_camera(),
            Self::LessCompressed => {
                let more = u128::from(one.bytes) * 100;
                let least = u128::from(other.bytes) * u128::from(LESS_SQUEEZED_PERCENT);
                both().is_some_and(|(one, other)| one == other) && more >= least
            }
        }
    }
}

impl Facts {
    /// What this version has over the other, the weightiest first.
    #[must_use]
    pub fn merits_over(&self, other: &Self) -> Vec<Merit> {
        Merit::ALL.into_iter().filter(|merit| merit.is_had(self, other)).collect()
    }

    /// Whether the file says which camera took it and when.
    #[must_use]
    pub const fn is_from_camera(&self) -> bool {
        self.camera.is_some() && self.local.is_some() && !self.clock_guessed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;
    use crate::facts::MediaKind;
    use crate::hash::ContentHash;
    use crate::moment::LocalSecond;
    use crate::shape::Dimensions;

    fn photo(bytes: u64, width: u32) -> Facts {
        let bare = Facts::bare("a.jpg".into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]));
        Facts { bytes, shape: Dimensions::try_new(width, 100), ..bare }
    }

    #[test]
    fn a_merit_is_told_of_the_better_one_alone() {
        let plain = photo(1000, 100);
        let clip = Some(ContentHash::from_bytes([2; 32]));
        let shot = Facts {
            camera: Camera::parse("Pixel"),
            local: Some(LocalSecond::from_unix(9)),
            ..plain.clone()
        };
        let cut = Facts { cut_short: true, ..plain.clone() };
        for (better, worse, merit) in [
            (&plain, &cut, Merit::Whole),
            (&Facts { clip, ..plain.clone() }, &plain, Merit::Moves),
            (&photo(1000, 101), &plain, Merit::MorePixels),
            (&shot, &plain, Merit::FromCamera),
            (&photo(1100, 100), &plain, Merit::LessCompressed),
        ] {
            assert_eq!(better.merits_over(worse), [merit]);
            assert_eq!(worse.merits_over(better), [], "{merit:?}");
        }
    }

    #[test]
    fn each_merit_has_words_of_its_own() {
        let words: std::collections::BTreeSet<_> =
            Merit::ALL.into_iter().map(Merit::words).collect();
        assert_eq!(words.len(), Merit::ALL.len());
        assert_eq!(Merit::MorePixels.words(), "more pixels");
    }

    #[test]
    fn little_more_in_a_file_or_a_clock_only_guessed_is_no_merit() {
        assert_eq!(photo(1099, 100).merits_over(&photo(1000, 100)), []);
        assert_eq!(photo(9000, 100).merits_over(&photo(1000, 101)), [], "of fewer pixels");
        let guessed = Facts {
            camera: Camera::parse("Pixel"),
            local: Some(LocalSecond::from_unix(9)),
            clock_guessed: true,
            ..photo(1000, 100)
        };
        assert_eq!(guessed.merits_over(&photo(1000, 100)), []);
    }
}
