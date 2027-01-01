use std::path::{Path, PathBuf};

use crate::camera::Camera;
use crate::hash::{ContentHash, VisualHash};
use crate::live::LiveId;
use crate::moment::{Fraction, LocalSecond, UtcSecond};
use crate::place::Place;
use crate::said::Said;
use crate::shape::Dimensions;
use crate::shot::Shot;

mod alike;
mod google;
mod merit;
mod tucked;

pub(crate) use google::before_trash;
pub use google::{Dated, Google};
pub use merit::Merit;
pub use tucked::is_tucked_away;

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
    /// neither a photo nor a video. Google calls the clip of a motion photo
    /// `.mp`, or `.mp~2` where a name is taken.
    #[must_use]
    pub fn from_extension(extension: &str) -> Option<Self> {
        let extension = extension.to_ascii_lowercase();
        let is_in = |names: &[&str]| names.contains(&extension.as_str());
        if is_in(Self::PHOTOS) || is_in(Self::RAWS) {
            Some(Self::Photo)
        } else {
            (is_in(Self::VIDEOS) || Self::is_clip(&extension)).then_some(Self::Video)
        }
    }

    /// Whether an extension, in any case, is that of a motion photo's clip,
    /// which few programs open by that name.
    #[must_use]
    pub fn is_clip(extension: &str) -> bool {
        let is_number =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        let extension = extension.to_ascii_lowercase();
        let numbered = |rest: &str| rest.strip_prefix('~').is_some_and(is_number);
        extension.strip_prefix("mp").is_some_and(|rest| rest.is_empty() || numbered(rest))
    }

    /// The extensions of every kind of photo, those of raw files last.
    pub fn photo_extensions() -> impl Iterator<Item = &'static str> {
        Self::PHOTOS.iter().chain(Self::RAWS).copied()
    }

    /// Whether a file is a camera's raw file, by its extension.
    #[must_use]
    pub fn is_raw(path: &Path) -> bool {
        let extension = path.extension().and_then(|extension| extension.to_str());
        extension.is_some_and(|name| Self::RAWS.iter().any(|raw| raw.eq_ignore_ascii_case(name)))
    }
}

/// What was read from one photo or video.
#[derive(Clone, Debug, PartialEq)]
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
    /// When it was taken, in universal time, as the file says.
    pub utc: Option<UtcSecond>,
    /// When a file to import was taken, in universal time, as its name says;
    /// only known where nothing else says when.
    pub named: Option<UtcSecond>,
    /// When the file was last changed.
    pub modified: Option<UtcSecond>,
    /// Its width and height.
    pub shape: Option<Dimensions>,
    /// The camera that took it.
    pub camera: Option<Camera>,
    /// The hash of its picture, for finding resized and recompressed copies.
    pub visual: Option<VisualHash>,
    /// Where it was taken, as the file says.
    pub place: Option<Place>,
    /// What the file beside it in a Takeout says of it.
    pub google: Option<Box<Google>>,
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
    /// The hash of the clip a motion photo holds after its picture.
    pub clip: Option<ContentHash>,
    /// Whether the picture ends before it should: the file was cut short.
    pub cut_short: bool,
}

impl Facts {
    const UNKNOWN: Self = Self {
        path: PathBuf::new(),
        bytes: 0,
        kind: MediaKind::Photo,
        content: ContentHash::from_bytes([0; 32]),
        local: None,
        fraction: None,
        utc: None,
        named: None,
        modified: None,
        shape: None,
        camera: None,
        visual: None,
        place: None,
        google: None,
        aliases: Vec::new(),
        said: None,
        clock_guessed: false,
        live: None,
        shot: None,
        clip: None,
        cut_short: false,
    };

    /// A file of the given kind and hash at `path`, of which nothing else is
    /// known.
    #[must_use]
    pub fn bare(path: PathBuf, kind: MediaKind, content: ContentHash) -> Self {
        Self { path, kind, content, ..Self::UNKNOWN }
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

    /// When a photo was taken, by the local clock; none for a video, or
    /// where the clock was only guessed.
    #[must_use]
    pub fn moment(&self) -> Option<LocalSecond> {
        self.local.filter(|_| self.is_photo() && !self.clock_guessed)
    }

    /// The universal time the file was taken, if only as its name says, or
    /// else last changed.
    #[must_use]
    pub fn stamp(&self) -> Option<UtcSecond> {
        self.taken_utc().or(self.named).or(self.modified)
    }

    /// The day the file was taken, by the local clock if known, else by its
    /// universal stamp.
    pub fn calendar_date(&self) -> Option<time::Date> {
        self.local.and_then(LocalSecond::date).or_else(|| self.stamp().and_then(UtcSecond::date))
    }
}
