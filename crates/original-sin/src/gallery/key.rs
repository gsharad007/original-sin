//! What a picture on the GPU is of: a photo with its edits, small, fitted to
//! the screen or a piece of it at its own size, or a tile of the map.

use std::path::{Path, PathBuf};

use sin_catalog::map::TileKey;
use sin_catalog::{Develop, Entry};
use sin_core::ContentHash;
use sin_imaging::develop::Part;
use sin_imaging::picture::{LARGE_THUMB_SIDE, THUMB_SIDE};

/// How much bigger than itself a small thumbnail may be drawn, as a share,
/// before a large one is asked for.
const STRETCH: f32 = 1.15;

/// A photo with its edits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub path: PathBuf,
    pub content: ContentHash,
    pub develop: Develop,
}

impl Look {
    /// The photo drawn with `develop`, whatever its saved edits are.
    #[must_use]
    pub fn with(entry: &Entry, develop: Develop) -> Self {
        Self { path: entry.path().to_path_buf(), content: entry.facts.content, develop }
    }

    #[must_use]
    pub fn of(entry: &Entry) -> Self {
        Self::with(entry, entry.meta.develop.clone())
    }

    /// Whether this is the same photo in the same shape, whatever its light
    /// and colours.
    #[must_use]
    pub fn is_shaped_as(&self, other: &Self) -> bool {
        (self.content, &self.path) == (other.content, &other.path)
            && self.develop.is_shaped_as(&other.develop)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A thumbnail no longer than so many pixels.
    Thumb(Look, u32),
    /// The photo no longer than so many pixels.
    Full(Look, u32),
    Tile(TileKey),
    /// This part of the photo, at its own size.
    Part(Look, Part),
}

impl Key {
    #[must_use]
    pub fn thumb(entry: &Entry) -> Self {
        Self::Thumb(Look::of(entry), THUMB_SIDE)
    }

    /// The thumbnail to draw so many pixels across: the small one, which is
    /// quicker to make and to keep, unless that would look soft.
    #[must_use]
    pub fn thumb_for(entry: &Entry, across: f32) -> Self {
        let small = f32::from(u16::try_from(THUMB_SIDE).unwrap_or(u16::MAX));
        let side = if across > small * STRETCH { LARGE_THUMB_SIDE } else { THUMB_SIDE };
        Self::Thumb(Look::of(entry), side)
    }

    /// The photo and whether this is all of it, for one picture to stand in
    /// for another whatever the edits and the size. No piece of a photo does.
    #[must_use]
    pub fn photo(&self) -> Option<(bool, &Path)> {
        match self {
            Self::Thumb(look, _) => Some((false, &look.path)),
            Self::Full(look, _) => Some((true, &look.path)),
            Self::Tile(_) | Self::Part(..) => None,
        }
    }

    /// The photo, and the edits this is a picture of, unless it is of a map.
    #[must_use]
    pub const fn look(&self) -> Option<&Look> {
        match self {
            Self::Thumb(look, _) | Self::Full(look, _) | Self::Part(look, _) => Some(look),
            Self::Tile(_) => None,
        }
    }

    /// The kind and photo, of which only the newest picture is worth making.
    #[must_use]
    pub fn place(&self) -> Option<(usize, &Path)> {
        self.photo().map(|(_, path)| (self.kind(), path))
    }

    /// Whether the other is a picture of as much of the same photo as this
    /// full or partial one, with whatever edits.
    pub(super) fn is_alike(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Full(look, _), Self::Full(other, _)) => look.path == other.path,
            (Self::Part(look, part), Self::Part(other, there)) => {
                part == there && look.path == other.path
            }
            _ => false,
        }
    }

    /// Whether this is a large thumbnail, for which a small one can stand in.
    #[must_use]
    pub const fn is_large_thumb(&self) -> bool {
        matches!(self, Self::Thumb(_, side) if *side > THUMB_SIDE)
    }

    pub(super) const fn kind(&self) -> usize {
        match self {
            Self::Thumb(..) if self.is_large_thumb() => 4,
            Self::Thumb(..) => 0,
            Self::Full(..) => 1,
            Self::Tile(_) => 2,
            Self::Part(..) => 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_is_stretched_a_little_before_the_large_one_is_made() {
        let entry = crate::app::library::testing::entry("a.jpg", "2024:03:01 10:00:00");
        let most = 256.0 * STRETCH;
        let sides = [200.0, most, most + 0.5].map(|across| Key::thumb_for(&entry, across));
        let sides = sides.map(|key| if let Key::Thumb(_, side) = key { side } else { 0 });
        assert_eq!(sides, [THUMB_SIDE, THUMB_SIDE, LARGE_THUMB_SIDE]);
    }
}
