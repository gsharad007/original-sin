use std::path::{Path, PathBuf};

use crate::camera::Camera;
use crate::hash::{ContentHash, VisualHash};
use crate::live::LiveId;
use crate::moment::{LocalSecond, UtcSecond};
use crate::place::Place;
use crate::said::Said;
use crate::shape::Dimensions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video,
}

impl MediaKind {
    const PHOTOS: &'static [&'static str] = &[
        "jpg", "jpeg", "png", "heic", "heif", "hif", "avif", "webp", "gif", "tif", "tiff", "bmp",
        "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf",
    ];
    const VIDEOS: &'static [&'static str] =
        &["mp4", "mov", "m4v", "avi", "mkv", "3gp", "mts", "wmv", "webm"];

    #[must_use]
    pub fn from_extension(extension: &str) -> Option<Self> {
        let extension = extension.to_ascii_lowercase();
        let is_in = |names: &[&str]| names.contains(&extension.as_str());
        if is_in(Self::PHOTOS) {
            Some(Self::Photo)
        } else {
            is_in(Self::VIDEOS).then_some(Self::Video)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Facts {
    pub path: PathBuf,
    pub bytes: u64,
    pub kind: MediaKind,
    pub content: ContentHash,
    pub local: Option<LocalSecond>,
    pub utc: Option<UtcSecond>,
    pub modified: Option<UtcSecond>,
    pub shape: Option<Dimensions>,
    pub camera: Option<Camera>,
    pub visual: Option<VisualHash>,
    pub place: Option<Place>,
    pub caption: Option<String>,
    pub aliases: Vec<ContentHash>,
    /// The stars, tags and people the file itself holds, if any.
    pub said: Option<Box<Said>>,
    /// Whether `local` was worked out from `utc` and the clock of the
    /// photos taken nearest, or this computer's, rather than said by the
    /// file: a video that gives only universal time.
    pub clock_guessed: bool,
    /// The identifier Apple writes into both halves of a Live Photo.
    pub live: Option<LiveId>,
}

impl Facts {
    const RICHER_PIXELS_PERCENT: u64 = 125;
    const RICHER_BYTES_FACTOR: u64 = 2;

    #[must_use]
    pub const fn bare(path: PathBuf, kind: MediaKind, content: ContentHash) -> Self {
        Self {
            path,
            bytes: 0,
            kind,
            content,
            local: None,
            utc: None,
            modified: None,
            shape: None,
            camera: None,
            visual: None,
            place: None,
            caption: None,
            aliases: Vec::new(),
            said: None,
            clock_guessed: false,
            live: None,
        }
    }

    #[must_use]
    pub fn richer_than(&self, other: &Self) -> bool {
        let Some((mine, theirs)) = self.shape.zip(other.shape) else { return false };
        let (mine, theirs) = (u128::from(mine.pixels()), u128::from(theirs.pixels()));
        let more_pixels = mine * 100 >= theirs * u128::from(Self::RICHER_PIXELS_PERCENT);
        let less_squeezed =
            mine >= theirs && self.bytes >= other.bytes.saturating_mul(Self::RICHER_BYTES_FACTOR);
        self.is_photo() && other.is_photo() && (more_pixels || less_squeezed)
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn is_photo(&self) -> bool {
        self.kind == MediaKind::Photo
    }

    #[must_use]
    pub fn moment(&self) -> Option<LocalSecond> {
        self.local.filter(|_| self.is_photo())
    }

    #[must_use]
    pub fn has_compatible_shape(&self, other: &Self) -> bool {
        self.shape
            .zip(other.shape)
            .is_none_or(|(lhs, rhs)| lhs.aspect().is_compatible(rhs.aspect()))
    }

    #[must_use]
    pub fn shot_alike(&self, other: &Self) -> bool {
        self.moment().is_some_and(|moment| Some(moment) == other.moment())
            && self.has_compatible_shape(other)
            && Camera::is_compatible(self.camera.as_ref(), other.camera.as_ref())
    }

    #[must_use]
    pub fn looks_like(&self, other: &Self) -> bool {
        self.is_photo()
            && other.is_photo()
            && self.visual.zip(other.visual).is_some_and(|(lhs, rhs)| lhs.looks_like(rhs))
    }

    #[must_use]
    pub fn stamp(&self) -> Option<UtcSecond> {
        self.utc.or(self.modified)
    }

    pub fn calendar_date(&self) -> Option<time::Date> {
        self.local.and_then(LocalSecond::date).or_else(|| self.stamp().and_then(UtcSecond::date))
    }
}
