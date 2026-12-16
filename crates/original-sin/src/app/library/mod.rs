//! The library browser: what is shown, what is chosen, and what the user says
//! about each photo. Pure state; every effect leaves as a [`Cmd`].

pub(crate) mod backup;
pub(crate) mod browse;
pub(crate) mod collage;
pub(crate) mod colours;
pub(crate) mod describe;
pub(crate) mod details;
pub(crate) mod edit;
pub(crate) mod faces;
pub(crate) mod family;
pub(crate) mod folders;
pub(crate) mod growing;
pub(crate) mod history;
pub(crate) mod judging;
pub(crate) mod load;
pub(crate) mod merge;
pub(crate) mod organise;
pub(crate) mod print;
pub(crate) mod prints;
pub(crate) mod retouch;
pub(crate) mod rights;
pub(crate) mod share;
pub(crate) mod slideshow;
pub(crate) mod sorting;
mod stacking;
pub(crate) mod stitch;
pub(crate) mod things;
pub(crate) mod tools;
pub(crate) mod upload;
pub(crate) mod video;
pub(crate) mod viewer;
pub(crate) mod writeback;
pub(crate) mod writing;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use sin_catalog::gpx::Track;
use sin_catalog::places::Gazetteer;
use sin_catalog::{Albums, Catalog, Collection, Develop, Meta, Overview, Shares, Sort};
use sin_core::ContentHash;
use sin_library::export::{ExportItem, ExportOptions, Format};
use sin_library::faces::Candidate;
use sin_library::sheet::SheetItem;
use sin_library::watermark::Corner;

use crate::app::tasks::{Kind, Tasks};

pub(crate) use collage::Collaging;
pub(crate) use details::Details;
pub(crate) use edit::Field;
pub(crate) use faces::Faces;
pub(crate) use organise::Organising;
pub(crate) use print::Printing;
pub(crate) use retouch::Retouch;
pub(crate) use tools::{Purpose, Tool};
pub(crate) use viewer::{Viewer, Zoom};

pub(crate) const THUMB_SIZES: (f32, f32) = (64.0, 320.0);
/// The thumbnail cache's limit unless the user picks another: room for
/// about 120,000 thumbnails.
pub(crate) const THUMB_LIMIT: u64 = 2 << 30;
/// The limits offered for the thumbnail cache.
pub(crate) const THUMB_LIMITS: [u64; 5] = [512 << 20, 1 << 30, 2 << 30, 5 << 30, 10 << 30];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Closed,
    /// Being read for the first time; the Open task says how far.
    Opening,
    Open,
    Failed(String),
}

/// Text the user is typing into each field, kept until committed.
pub(crate) type Drafts = HashMap<Field, String>;

#[derive(Debug)]
pub struct Library {
    pub root: Option<PathBuf>,
    pub status: Status,
    pub catalog: Catalog,
    pub overview: Overview,
    pub collection: Collection,
    pub query: String,
    pub sort: Sort,
    pub shown: Vec<usize>,
    /// While only the best and most varied photos are shown, how many
    /// there were to show before they were picked.
    pub highlights: Option<usize>,
    pub selected: BTreeSet<usize>,
    pub focus: Option<usize>,
    pub anchor: Option<usize>,
    pub viewer: Option<Viewer>,
    pub thumb_size: f32,
    /// The most the thumbnail cache may hold, in bytes.
    pub thumb_limit: u64,
    /// What the thumbnail cache held when last measured.
    pub thumb_usage: Option<sin_library::thumbs::Usage>,
    /// The graphics card that draws edits, when one does.
    pub card: Option<String>,
    /// Each library's backup folder.
    pub backups: backup::Backups,
    pub drafts: Drafts,
    pub format: Format,
    /// Where the export watermark goes.
    pub corner: Corner,
    /// Work under way in the background.
    pub tasks: Tasks,
    pub notice: Option<String>,
    pub track: Option<Track>,
    pub gazetteer: Option<Gazetteer>,
    pub today: (u8, u8),
    pub history: history::History,
    pub details: Option<Details>,
    pub asked_details: Option<(PathBuf, Develop)>,
    pub retouch: Retouch,
    pub faces: Faces,
    pub organising: Organising,
    /// What photos show, as named so far.
    pub things: sin_library::things::Things,
    /// The words written in photos, as read so far.
    pub writing: sin_library::writing::Writing,
    /// How sharp photos are and whether eyes are shut, as judged so far.
    pub qualities: sin_library::quality::Qualities,
    /// The best photo of each burst, while bursts are shown.
    pub best_shots: std::collections::BTreeSet<usize>,
    /// What the screen shows, for photos to be turned into.
    pub screen: colours::Colours,
    /// Where each photo looked at so far sits, to search by description.
    pub points: sin_library::points::Points,
    /// Whether the search's words are read as a description.
    pub by_description: bool,
    /// Whether RAW+JPEG pairs and Live Photos show as separate files
    /// rather than one photo each.
    pub separate_pairs: bool,
    /// Whether what is said about JPEG and PNG photos is written into the
    /// photos too, or only into their sidecars.
    pub write_back: writeback::Details,
    /// The description last read, and its point.
    pub description: Option<(String, Vec<f32>)>,
    /// The folders added to the library, each with whether it is there.
    pub folders: Vec<(PathBuf, bool)>,
    /// The folders the shell was last asked to watch.
    pub watching: Vec<PathBuf>,
    /// How many photos there were before reading the library again for
    /// photos noticed coming or going.
    pub arriving: Option<usize>,
    /// Photos came or went while the library could not be read again.
    pub noticed: bool,
    pub printing: Printing,
    pub collaging: Collaging,
    pub slideshowing: slideshow::Slideshowing,
    /// The albums shared with family, as the library keeps them.
    pub shares: Shares,
    /// The dialog for sharing an album.
    pub sharing: family::Asking,
    /// What copies made for others say about themselves.
    pub copy_details: rights::CopyDetails,
    /// Creators and copyrights saved by name, in name order.
    pub templates: Vec<rights::Template>,
    /// Playing and trimming videos.
    pub video: video::Video,
    /// Sorting through photos one at a time, and what was sorted.
    pub sorting: Option<sorting::Sorting>,
    /// The dialog for a video of one person growing up.
    pub growing: growing::Growing,
}

impl Default for Library {
    #[expect(clippy::too_many_lines, reason = "one line per field")]
    fn default() -> Self {
        Self {
            root: None,
            status: Status::Closed,
            catalog: Catalog::default(),
            overview: Overview::default(),
            collection: Collection::All,
            query: String::new(),
            sort: Sort::default(),
            shown: Vec::new(),
            highlights: None,
            selected: BTreeSet::new(),
            focus: None,
            anchor: None,
            viewer: None,
            thumb_size: 144.0,
            thumb_limit: THUMB_LIMIT,
            thumb_usage: None,
            card: None,
            backups: backup::Backups::new(),
            drafts: Drafts::from([
                (Field::Template, "{name}".to_owned()),
                (Field::Side, "2048".to_owned()),
            ]),
            format: Format::Jpeg { quality: 90 },
            corner: Corner::BottomRight,
            tasks: Tasks::default(),
            notice: None,
            track: None,
            gazetteer: None,
            today: (1, 1),
            history: history::History::default(),
            details: None,
            asked_details: None,
            retouch: Retouch::default(),
            faces: Faces::default(),
            organising: Organising::default(),
            things: sin_library::things::Things::default(),
            writing: sin_library::writing::Writing::default(),
            qualities: sin_library::quality::Qualities::default(),
            best_shots: std::collections::BTreeSet::new(),
            screen: colours::Colours::default(),
            points: sin_library::points::Points::default(),
            by_description: false,
            separate_pairs: false,
            write_back: writeback::Details::InSidecars,
            description: None,
            folders: Vec::new(),
            watching: Vec::new(),
            arriving: None,
            noticed: false,
            printing: Printing::default(),
            collaging: Collaging::default(),
            slideshowing: slideshow::Slideshowing::default(),
            shares: Shares::default(),
            sharing: family::Asking::default(),
            copy_details: rights::CopyDetails::default(),
            templates: Vec::new(),
            video: video::Video::default(),
            sorting: None,
            growing: growing::Growing::default(),
        }
    }
}

#[derive(Debug)]
pub enum Msg {
    Load(load::Msg),
    Browse(browse::Msg),
    View(viewer::Msg),
    Edit(edit::Msg),
    Tool(tools::Msg),
    Retouch(retouch::Msg),
    Faces(faces::Msg),
    Organise(organise::Msg),
    Things(things::Msg),
    Writing(writing::Msg),
    Judging(judging::Msg),
    Colours(colours::Msg),
    Print(print::Msg),
    Collage(collage::Msg),
    Merge(merge::Msg),
    Stitch(stitch::Msg),
    Prints(prints::Msg),
    Slideshow(slideshow::Msg),
    Growing(growing::Msg),
    Backup(backup::Msg),
    Share(share::Msg),
    Upload(upload::Msg),
    Family(family::Msg),
    Describe(describe::Msg),
    Folders(folders::Msg),
    Rights(rights::Msg),
    Video(video::Msg),
    Writeback(writeback::Msg),
    Sorting(sorting::Msg),
}

#[derive(Debug, PartialEq)]
#[must_use]
pub enum Cmd {
    Open {
        root: PathBuf,
    },
    /// Write each photo's sidecar, or a virtual copy's by its number.
    Write {
        root: PathBuf,
        items: Vec<(PathBuf, u16, Meta)>,
    },
    /// Write the details into the photos themselves, after their sidecars.
    WriteInto {
        root: PathBuf,
        items: writeback::Items,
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
    PickFolder(Purpose),
    PickGpx,
    /// Ask for music for a slideshow.
    PickMusic,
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
    },
    ReadPicasa {
        root: PathBuf,
    },
    Analyse {
        root: PathBuf,
        photos: Vec<(PathBuf, ContentHash)>,
    },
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
    GroupFaces(Vec<Candidate>),
    FindThings(things::Hunt),
    /// Keep the words photos show in the cache, after one was taken off.
    SaveThings(sin_library::things::Things),
    /// Keep the faces found in the cache, after one was taken out of a
    /// group.
    SaveFaces(sin_library::faces::Faces),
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
    MakeThumbnails {
        root: PathBuf,
        photos: Vec<(PathBuf, ContentHash)>,
        /// The most the cache may hold, in bytes; it is trimmed to fit.
        limit: u64,
    },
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
                | Self::MakeThumbnails { .. }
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
            Self::MakeThumbnails { .. } => Kind::Thumbnails,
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

impl Library {
    pub fn on(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Load(msg) => self.load(msg),
            Msg::Browse(msg) => {
                self.browse(msg);
                self.read_search()
            }
            Msg::View(msg) => self.no_command(|library| library.view(msg)),
            Msg::Edit(msg) => self.edit(msg),
            Msg::Tool(msg) => self.tool(msg),
            Msg::Retouch(msg) => self.retouch(msg),
            Msg::Faces(msg) => self.faces(msg),
            Msg::Organise(msg) => self.organise(msg),
            Msg::Sorting(msg) => self.sort_through(msg),
            other => self.on_tool(other),
        }
    }

    /// What the Tools menu and the work it starts say.
    fn on_tool(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Things(msg) => self.things(msg),
            Msg::Writing(msg) => self.writing(msg),
            Msg::Judging(msg) => self.judging(msg),
            Msg::Colours(msg) => self.colours(msg),
            Msg::Describe(msg) => self.describe(msg),
            Msg::Folders(msg) => self.folders(msg),
            Msg::Rights(msg) => self.rights(msg),
            Msg::Video(msg) => self.video(msg),
            Msg::Writeback(msg) => self.writeback(msg),
            other => self.on_making(other),
        }
    }

    /// What making pages, collages, merged photos, videos and backups say.
    fn on_making(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Print(msg) => self.print(msg),
            Msg::Collage(msg) => self.collage(msg),
            Msg::Merge(msg) => self.merge(msg),
            Msg::Stitch(msg) => self.stitch(msg),
            Msg::Prints(msg) => self.split_prints(msg),
            Msg::Slideshow(msg) => self.slideshow(msg),
            Msg::Growing(msg) => self.grow(msg),
            Msg::Backup(msg) => self.backup(msg),
            other => self.on_sharing(other),
        }
    }

    /// What galleries, uploads and shared albums say.
    fn on_sharing(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Share(msg) => self.share(msg),
            Msg::Upload(msg) => self.upload(msg),
            Msg::Family(msg) => self.family(msg),
            _ => Vec::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.status == Status::Open
    }

    /// The photos an edit applies to: the one in the viewer, else the
    /// selection, else the focused photo.
    pub fn targets(&self) -> Vec<usize> {
        if let Some(viewer) = &self.viewer {
            return vec![viewer.at];
        }
        if self.selected.is_empty() {
            self.focus.into_iter().collect()
        } else {
            self.selected.iter().copied().collect()
        }
    }

    /// The photo whose details the info panel shows.
    pub fn current(&self) -> Option<usize> {
        self.viewer.as_ref().map(|v| v.at).or(self.focus)
    }
}

macro_rules! into_library {
    ($($module:ident => $variant:ident),*) => {
        $(impl From<$module::Msg> for Msg {
            fn from(msg: $module::Msg) -> Self {
                Self::$variant(msg)
            }
        })*
    };
}

into_library!(
    load => Load,
    browse => Browse,
    viewer => View,
    edit => Edit,
    tools => Tool,
    retouch => Retouch,
    faces => Faces,
    organise => Organise,
    things => Things,
    writing => Writing,
    judging => Judging,
    colours => Colours,
    print => Print,
    collage => Collage,
    merge => Merge,
    stitch => Stitch,
    prints => Prints,
    slideshow => Slideshow,
    growing => Growing,
    backup => Backup,
    share => Share,
    upload => Upload,
    family => Family,
    describe => Describe,
    folders => Folders,
    rights => Rights,
    video => Video,
    writeback => Writeback,
    sorting => Sorting
);

/// A count and its noun, `one` for a single one and `many` otherwise.
fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
pub(crate) mod testing {
    use sin_catalog::{Albums, Catalog, Entry, Meta};
    use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};

    use super::*;
    use sin_cast::SaturatingFrom;

    pub(crate) fn entry(name: &str, when: &str) -> Entry {
        let content = ContentHash::from_bytes(blake_like(name));
        let facts = Facts {
            local: LocalSecond::parse_exif(when),
            bytes: u64::saturating_from(name.len()),
            ..Facts::bare(PathBuf::from(name), kind_of(name), content)
        };
        Entry::new(facts, Meta::default())
    }

    /// A video by its extension, like the real scan; a photo otherwise.
    fn kind_of(name: &str) -> MediaKind {
        let extension = std::path::Path::new(name).extension().and_then(|e| e.to_str());
        extension.and_then(MediaKind::from_extension).unwrap_or(MediaKind::Photo)
    }

    fn blake_like(name: &str) -> [u8; 32] {
        let mut bytes = [0u8; 32];
        for (slot, byte) in bytes.iter_mut().zip(name.bytes().cycle()) {
            *slot = byte;
        }
        bytes[31] = u8::try_from(name.len()).unwrap_or(0);
        bytes
    }

    /// An open library of `names`, dated one day apart in 2024.
    pub(crate) fn library(names: &[&str]) -> Library {
        let entries = names
            .iter()
            .enumerate()
            .map(|(at, name)| entry(name, &format!("2024:03:{:02} 10:00:00", at + 1)))
            .collect();
        let mut library = Library { root: Some("/lib".into()), ..Library::default() };
        library.adopt(Catalog::new(entries, Albums::default()), None);
        library
    }
}

#[cfg(test)]
mod tests {
    use super::testing::library;
    use super::*;

    #[test]
    fn edits_go_to_the_viewer_then_the_selection_then_the_focus() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
        library.focus = Some(2);
        assert_eq!(library.targets(), [2]);
        library.selected = [0, 1].into();
        assert_eq!(library.targets(), [0, 1]);
        library.viewer = Some(Viewer::new(1));
        assert_eq!((library.targets(), library.current()), (vec![1], Some(1)));
    }

    #[test]
    fn background_commands_name_the_kind_of_work_they_start() {
        let root = PathBuf::from("/lib");
        let ahead = Cmd::MakeThumbnails { root: root.clone(), photos: Vec::new(), limit: 0 };
        let looks = Cmd::Analyse { root, photos: Vec::new() };
        let kinds = [ahead.kind(), looks.kind(), Cmd::Places.kind(), Cmd::PickGpx.kind()];
        assert_eq!(
            kinds,
            [Some(Kind::Thumbnails), Some(Kind::LookAlikes), Some(Kind::Places), None]
        );
    }

    #[test]
    fn a_new_library_is_closed() {
        let library = Library::default();
        assert!(!library.is_open() && library.targets().is_empty() && library.current().is_none());
    }
}
