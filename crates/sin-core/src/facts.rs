use std::path::{Path, PathBuf};

use crate::camera::Camera;
use crate::hash::{ContentHash, VisualHash};
use crate::live::LiveId;
use crate::moment::{Fraction, LocalSecond, UtcSecond};
use crate::place::Place;
use crate::said::Said;
use crate::shape::Dimensions;
use crate::shot::Shot;

/// Whether a file is a photo or a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    /// A still picture.
    Photo,
    /// A moving picture.
    Video,
}

impl MediaKind {
    const PHOTOS: &'static [&'static str] =
        &["jpg", "jpeg", "png", "heic", "heif", "hif", "avif", "webp", "gif", "tif", "tiff", "bmp"];
    const RAWS: &'static [&'static str] = &[
        "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "rwl", "raf", "pef",
        "srw", "x3f",
    ];
    const VIDEOS: &'static [&'static str] =
        &["mp4", "mov", "m4v", "avi", "mkv", "3gp", "mts", "m2ts", "mpg", "mpeg", "wmv", "webm"];

    /// The kind of file an extension, in any case, names; none if it is
    /// neither a photo nor a video.
    #[must_use]
    pub fn from_extension(extension: &str) -> Option<Self> {
        let extension = extension.to_ascii_lowercase();
        let is_in = |names: &[&str]| names.contains(&extension.as_str());
        if is_in(Self::PHOTOS) || is_in(Self::RAWS) {
            Some(Self::Photo)
        } else {
            is_in(Self::VIDEOS).then_some(Self::Video)
        }
    }

    /// Whether a file is a camera's raw file, by its extension.
    #[must_use]
    pub fn is_raw(path: &Path) -> bool {
        let extension = path.extension().and_then(|extension| extension.to_str());
        extension.is_some_and(|name| Self::RAWS.iter().any(|raw| raw.eq_ignore_ascii_case(name)))
    }
}

/// What was read from one photo or video.
#[derive(Clone, Debug)]
pub struct Facts {
    /// Where the file is, within its folder.
    pub path: PathBuf,
    /// How many bytes it holds.
    pub bytes: u64,
    /// Whether it is a photo or a video.
    pub kind: MediaKind,
    /// The hash of its bytes.
    pub content: ContentHash,
    /// When it was taken, by the clock of the place it was taken.
    pub local: Option<LocalSecond>,
    /// How far into that second, which tells the frames of a burst apart.
    pub fraction: Option<Fraction>,
    /// When it was taken, in universal time.
    pub utc: Option<UtcSecond>,
    /// When the file was last changed.
    pub modified: Option<UtcSecond>,
    /// Its width and height.
    pub shape: Option<Dimensions>,
    /// The camera that took it.
    pub camera: Option<Camera>,
    /// The hash of its picture, for finding resized and recompressed copies.
    pub visual: Option<VisualHash>,
    /// Where it was taken.
    pub place: Option<Place>,
    /// The caption its sidecar gives.
    pub caption: Option<String>,
    /// The hashes of the files it was copied from, as the import ledger keeps
    /// them, when stamping it changed its bytes.
    pub aliases: Vec<ContentHash>,
    /// The stars, tags and people the file itself holds, if any.
    pub said: Option<Box<Said>>,
    /// Whether `local` was worked out from `utc` and the clock of the
    /// photos taken nearest, or this computer's, rather than said by the
    /// file: a video that gives only universal time.
    pub clock_guessed: bool,
    /// The identifier Apple writes into both halves of a Live Photo.
    pub live: Option<LiveId>,
    /// How the camera was set, if the file says.
    pub shot: Option<Box<Shot>>,
}

impl Facts {
    const RICHER_PIXELS_PERCENT: u64 = 125;
    const RICHER_BYTES_FACTOR: u64 = 2;

    /// A file of the given kind and hash at `path`, of which nothing else is
    /// known.
    #[must_use]
    pub const fn bare(path: PathBuf, kind: MediaKind, content: ContentHash) -> Self {
        Self {
            path,
            bytes: 0,
            kind,
            content,
            local: None,
            fraction: None,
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
            shot: None,
        }
    }

    /// Whether this photo has a quarter more pixels than `other`, or as many
    /// and twice the bytes: a better copy worth offering.
    #[must_use]
    pub fn richer_than(&self, other: &Self) -> bool {
        let Some((mine, theirs)) = self.shape.zip(other.shape) else { return false };
        let (mine, theirs) = (u128::from(mine.pixels()), u128::from(theirs.pixels()));
        let more_pixels = mine * 100 >= theirs * u128::from(Self::RICHER_PIXELS_PERCENT);
        let less_squeezed =
            mine >= theirs && self.bytes >= other.bytes.saturating_mul(Self::RICHER_BYTES_FACTOR);
        self.is_photo() && other.is_photo() && (more_pixels || less_squeezed)
    }

    /// Where the file is, within its folder.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the file is a photo.
    #[must_use]
    pub fn is_photo(&self) -> bool {
        self.kind == MediaKind::Photo
    }

    /// When a photo was taken, by the local clock; none for a video.
    #[must_use]
    pub fn moment(&self) -> Option<LocalSecond> {
        self.local.filter(|_| self.is_photo())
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

    /// Whether the two photos' pictures look alike.
    #[must_use]
    pub fn looks_like(&self, other: &Self) -> bool {
        self.is_photo()
            && other.is_photo()
            && self.visual.zip(other.visual).is_some_and(|(lhs, rhs)| lhs.looks_like(rhs))
    }

    /// The universal time the file was taken, or else last changed.
    #[must_use]
    pub fn stamp(&self) -> Option<UtcSecond> {
        self.utc.or(self.modified)
    }

    /// The day the file was taken, by the local clock if known, else by its
    /// universal stamp.
    pub fn calendar_date(&self) -> Option<time::Date> {
        self.local.and_then(LocalSecond::date).or_else(|| self.stamp().and_then(UtcSecond::date))
    }
}
