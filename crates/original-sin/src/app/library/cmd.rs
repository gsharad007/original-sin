use std::path::PathBuf;

use sin_catalog::{Albums, Develop, Meta, Shares};
use sin_core::ContentHash;
use sin_output::export::{ExportItem, ExportOptions};
use sin_output::sheet::{Layout, SheetItem};
use sin_sight::faces::Candidate;

use super::tools::Purpose;
use super::{
    alikes, collage, describe, faces, family, growing, judging, merge, print, prints, remake,
    retouch, share, slideshow, stitch, things, upload, video, writing,
};
use crate::app::tasks::Kind;

#[derive(Debug, PartialEq)]
#[must_use]
pub enum Cmd {
    /// Read a library, and if asked every file of it again, changed or not.
    Open {
        root: PathBuf,
        again: bool,
    },
    /// Read again, once every save is on disk, what these sidecars and
    /// records say that were written.
    Retell {
        root: PathBuf,
        files: Vec<PathBuf>,
    },
    /// Write each photo's sidecar, or a virtual copy's by its number.
    Write {
        root: PathBuf,
        items: Vec<(PathBuf, u16, Meta)>,
    },
    SaveAlbums {
        root: PathBuf,
        albums: Albums,
    },
    /// Keep the record of the shared albums in the library.
    SaveShares {
        root: PathBuf,
        shares: Shares,
    },
    /// Keep what updating shared albums did in the library it was done
    /// for, which is not the one open now.
    KeepUpdates {
        root: PathBuf,
        updates: Vec<family::Update>,
    },
    /// Keep the albums, people and favourites an import brought.
    KeepGains {
        root: PathBuf,
        gains: sin_core::Gains,
    },
    PickFolder(Purpose),
    PickGpx,
    /// Ask for music for a slideshow.
    PickMusic,
    /// Read how a file was made.
    ReadMaking(remake::Asking),
    /// Ask for a file made here, and read how it was made.
    PickMade(remake::Asking),
    /// Ask for the music a video was made with.
    FindMusic,
    /// Ask for the screen's colour profile file.
    PickProfile,
    Export {
        root: PathBuf,
        items: Vec<ExportItem>,
        options: ExportOptions,
    },
    Sheet {
        root: PathBuf,
        items: Vec<SheetItem>,
        folder: PathBuf,
        /// The name and layout of the one sheet these are, to make it again.
        again: Option<(String, Layout)>,
    },
    ReadPicasa {
        root: PathBuf,
    },
    Analyse {
        root: PathBuf,
        photos: Vec<(PathBuf, ContentHash)>,
    },
    /// Read whether photos that look the same hold one picture.
    ReadPictures(alikes::Reading),
    Details {
        root: PathBuf,
        path: PathBuf,
        content: ContentHash,
        develop: Develop,
    },
    Places,
    /// The colour of a photo at a point of its camera picture, given as
    /// fractions, to balance its white to.
    Sample {
        root: PathBuf,
        path: PathBuf,
        point: (f64, f64),
    },
    /// Red pupils in a photo, its faces looked for upright after the
    /// user's quarter turns.
    FindRedEyes {
        root: PathBuf,
        path: PathBuf,
        turns: u8,
    },
    /// The profiles of the lenses that took the photos.
    FindLensProfiles {
        root: PathBuf,
        photos: Vec<retouch::Photo>,
    },
    OpenPath(PathBuf),
    FindFaces(faces::Hunt),
    /// Which asking this is, given back with the groups, and the faces.
    GroupFaces(u64, Vec<Candidate>),
    FindThings(things::Hunt),
    /// Keep the words photos show in the cache, after one was taken off.
    SaveThings(sin_sight::things::Things),
    /// Keep the faces found in the cache, after one was taken out of a
    /// group.
    SaveFaces(sin_sight::faces::Faces),
    ReadWriting(writing::Reading),
    /// Judge photos for blur and shut eyes.
    Judge(judging::Judging),
    /// Make pages of photos as a PDF, to print or keep.
    Print(print::Pages),
    /// Make a collage and save it in the library.
    Collage(collage::Making),
    /// Merge bracketed exposures and save the result in the library.
    Merge(merge::Merging),
    /// Stitch a panorama and save it in the library.
    Stitch(stitch::Stitching),
    /// Split scans of prints into a photo for each, saved in the library.
    Split(prints::Splitting),
    /// Make a slideshow video and save it in the library.
    Slideshow(slideshow::Showing),
    /// Make a video of one person growing up and save it in the library.
    Grow(Box<growing::Making>),
    /// Move, rename or bin files, in turn with sidecar writes.
    Organise {
        root: PathBuf,
        job: sin_library::organise::Job,
    },
    /// Make, in spare time and in this order, the thumbnails of these
    /// photos that the cache lacks.
    MakeThumbnails(Making),
    /// Copy what is new or changed into the backup folder, checking each
    /// copy; deep also compares the copies already there.
    Backup {
        root: PathBuf,
        to: PathBuf,
        deep: bool,
    },
    /// Make a web gallery of photos in a new folder.
    Gallery(share::Making),
    /// Upload copies of photos to a new Google Drive folder.
    Upload(Box<upload::Uploading>),
    /// Bring shared albums up to date with their Drive folders.
    Family(Box<family::Updating>),
    /// Look at photos to search them by description.
    Look(describe::Look),
    /// Work out a description's point; none lets go of the model.
    Read(Option<String>),
    /// Add a folder from elsewhere to the library.
    AddFolder {
        root: PathBuf,
        folder: PathBuf,
    },
    /// Take a folder out of the library, leaving its files.
    RemoveFolder {
        root: PathBuf,
        folder: PathBuf,
    },
    /// Watch these folders for photos coming and going, instead of any
    /// watched before.
    Watch(Vec<PathBuf>),
    /// Play the video at this full path from this many seconds in.
    Play {
        path: PathBuf,
        from: f64,
    },
    Pause,
    /// Show the video from this many seconds in.
    Seek {
        path: PathBuf,
        at: f64,
    },
    Mute(bool),
    /// Save part of a video as a new one beside it.
    Trim(video::Trimming),
    /// Stop the work of this kind.
    Stop(Kind),
}

/// The pictures to make ahead of being asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Making {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
    /// The most thumbnails may take, in bytes; they are trimmed to fit.
    pub limit: u64,
    /// Whether to keep screen-size copies of photos in added folders too.
    pub large: bool,
}

impl Cmd {
    /// The kind of background work the command starts, if any.
    #[must_use]
    pub const fn kind(&self) -> Option<Kind> {
        if self.keeps_the_library() {
            Some(self.keeping_kind())
        } else if self.looks_or_shares() {
            Some(self.looking_kind())
        } else if self.makes_something() {
            Some(self.making_kind())
        } else {
            None
        }
    }

    /// Whether the command reads, keeps or exports the library.
    const fn keeps_the_library(&self) -> bool {
        matches!(
            self,
            Self::Open { .. }
                | Self::Export { .. }
                | Self::Sheet { .. }
                | Self::ReadPicasa { .. }
                | Self::Analyse { .. }
                | Self::Places
                | Self::Organise { .. }
                | Self::MakeThumbnails(_)
                | Self::Backup { .. }
        )
    }

    /// Whether the command looks at the photos or shares them.
    const fn looks_or_shares(&self) -> bool {
        matches!(
            self,
            Self::FindFaces(_)
                | Self::FindThings(_)
                | Self::ReadWriting(_)
                | Self::Judge(_)
                | Self::Look(_)
                | Self::Gallery(_)
                | Self::Upload(_)
                | Self::Family(_)
        )
    }

    /// Whether the command makes pages or videos.
    const fn makes_something(&self) -> bool {
        matches!(
            self,
            Self::Print(_)
                | Self::Collage(_)
                | Self::Merge(_)
                | Self::Stitch(_)
                | Self::Split(_)
                | Self::Slideshow(_)
                | Self::Grow(_)
                | Self::Trim(_)
        )
    }

    /// The kind of work that reads, keeps or exports the library; a backup
    /// is the last of them.
    const fn keeping_kind(&self) -> Kind {
        match self {
            Self::Open { .. } => Kind::Open,
            Self::Export { .. } => Kind::Export,
            Self::Sheet { .. } => Kind::Sheet,
            Self::ReadPicasa { .. } => Kind::Picasa,
            Self::Analyse { .. } => Kind::LookAlikes,
            Self::Places => Kind::Places,
            Self::Organise { .. } => Kind::Organise,
            Self::MakeThumbnails(_) => Kind::Thumbnails,
            _ => Kind::Backup,
        }
    }

    /// The kind of work that looks at the photos or shares them; shared
    /// albums are the last of them.
    const fn looking_kind(&self) -> Kind {
        match self {
            Self::FindFaces(_) => Kind::Faces,
            Self::FindThings(_) => Kind::Things,
            Self::ReadWriting(_) => Kind::Writing,
            Self::Judge(_) => Kind::Judging,
            Self::Look(_) => Kind::Learn,
            Self::Gallery(_) => Kind::Gallery,
            Self::Upload(_) => Kind::Upload,
            _ => Kind::Family,
        }
    }

    /// The kind of work that makes pages and videos; trimming is the last
    /// of them.
    const fn making_kind(&self) -> Kind {
        match self {
            Self::Print(_) => Kind::Print,
            Self::Collage(_) => Kind::Collage,
            Self::Merge(_) => Kind::Merge,
            Self::Stitch(_) => Kind::Stitch,
            Self::Split(_) => Kind::Split,
            Self::Slideshow(_) => Kind::Slideshow,
            Self::Grow(_) => Kind::Grow,
            _ => Kind::Trim,
        }
    }
}
