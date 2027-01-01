//! What two files are to one another: one shot, one picture, or one a
//! better copy of the other.

use super::Facts;
use crate::camera::Camera;
use crate::edited::mark_in;
use crate::moment::Fraction;

/// How many hundredths of the other's pixels a better copy has.
const RICHER_PIXELS_PERCENT: u64 = 125;
/// How many times the other's bytes a better copy of as many pixels has.
const RICHER_BYTES_FACTOR: u64 = 2;

impl Facts {
    /// Whether this photo is a better copy worth offering than `other`: it
    /// is whole where the other was cut short, or it has a quarter more
    /// pixels, or as many and twice the bytes, or it moves where the other
    /// does not.
    #[must_use]
    pub fn richer_than(&self, other: &Self) -> bool {
        let are_photos = self.is_photo() && other.is_photo();
        if self.cut_short || other.cut_short {
            return are_photos && !self.cut_short;
        }
        let moves = self.clip.is_some() && other.clip.is_none();
        are_photos && (moves || self.has_more_in_it(other))
    }

    fn has_more_in_it(&self, other: &Self) -> bool {
        let Some((mine, theirs)) = self.shape.zip(other.shape) else { return false };
        let (mine, theirs) = (u128::from(mine.pixels()), u128::from(theirs.pixels()));
        let more_pixels = mine * 100 >= theirs * u128::from(RICHER_PIXELS_PERCENT);
        let less_squeezed =
            mine >= theirs && self.bytes >= other.bytes.saturating_mul(RICHER_BYTES_FACTOR);
        more_pixels || less_squeezed
    }

    /// Whether the two could be one picture by their shapes: true unless both
    /// are known and their aspect ratios differ.
    #[must_use]
    pub fn has_compatible_shape(&self, other: &Self) -> bool {
        self.shape
            .zip(other.shape)
            .is_none_or(|(lhs, rhs)| lhs.aspect().is_compatible(rhs.aspect()))
    }

    /// Whether the two photos were taken at the same second, and at the same
    /// fraction of it if both say, in compatible shapes, by compatible
    /// cameras.
    #[must_use]
    pub fn shot_alike(&self, other: &Self) -> bool {
        self.moment().is_some_and(|moment| Some(moment) == other.moment())
            && Fraction::is_compatible(self.fraction, other.fraction)
            && self.has_compatible_shape(other)
            && Camera::is_compatible(self.camera.as_ref(), other.camera.as_ref())
    }

    /// Whether the file is what Google calls an edited version of another:
    /// what someone changed on purpose stands for nothing else.
    #[must_use]
    pub fn is_edited(&self) -> bool {
        let stem = self.path.file_stem();
        stem.is_some_and(|stem| mark_in(&stem.to_string_lossy()).is_some())
    }

    /// Whether the two are videos started at the same second, as they or
    /// Google say, by compatible cameras.
    #[must_use]
    pub fn recorded_alike(&self, other: &Self) -> bool {
        !self.is_photo()
            && !other.is_photo()
            && self.seconds().any(|second| other.seconds().any(|then| then == second))
            && Camera::is_compatible(self.camera.as_ref(), other.camera.as_ref())
    }

    /// Whether the two photos' pictures look alike.
    #[must_use]
    pub fn looks_like(&self, other: &Self) -> bool {
        self.is_photo()
            && other.is_photo()
            && self.visual.zip(other.visual).is_some_and(|(lhs, rhs)| lhs.looks_like(rhs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::MediaKind;
    use crate::hash::ContentHash;
    use crate::moment::UtcSecond;

    #[test]
    fn only_videos_begun_at_one_known_second_are_one_recording() {
        let file = |kind, second: Option<i64>| Facts {
            utc: second.map(UtcSecond::from_unix),
            ..Facts::bare("a".into(), kind, ContentHash::from_bytes([1; 32]))
        };
        let recorded = file(MediaKind::Video, Some(9));
        assert!(recorded.recorded_alike(&file(MediaKind::Video, Some(9))));
        assert!(!recorded.recorded_alike(&file(MediaKind::Video, Some(8))));
        let undated = file(MediaKind::Video, None);
        assert!(!undated.recorded_alike(&undated));
        let still = file(MediaKind::Photo, Some(9));
        assert!(!recorded.recorded_alike(&still) && !still.recorded_alike(&recorded));
    }
}
