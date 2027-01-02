//! The library browser: what is shown, what is chosen, and what the user says
//! about each photo. Pure state; every effect leaves as a [`Cmd`].

pub(crate) mod alikes;
mod asking;
pub(crate) mod backup;
pub(crate) mod browse;
pub(crate) mod codes;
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
mod leaving;
pub(crate) mod load;
pub(crate) mod looks;
pub(crate) mod merge;
pub(crate) mod naming;
pub(crate) mod organise;
pub(crate) mod pace;
pub(crate) mod picks;
mod placing;
pub(crate) mod print;
pub(crate) mod prints;
pub(crate) mod relatives;
pub(crate) mod remake;
mod reread;
pub(crate) mod retouch;
pub(crate) mod rights;
pub(crate) mod share;
pub(crate) mod slideshow;
pub(crate) mod sorting;
mod stacking;
pub(crate) mod stitch;
pub(crate) mod studying;
mod tabs;
pub(crate) mod things;
pub(crate) mod tools;
pub(crate) mod upload;
pub(crate) mod video;
pub(crate) mod viewer;
mod work;
pub(crate) mod writing;

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;

use sin_catalog::gpx::Track;
use sin_catalog::places::Gazetteer;
use sin_catalog::{Catalog, Collection, Develop, Overview, Shares, Sort};
use sin_output::export::Format;
use sin_output::watermark::Corner;

use crate::app::tasks::{Kind, Tasks};

pub(crate) use collage::Collaging;
pub(crate) use details::Details;
pub(crate) use edit::Field;
pub(crate) use faces::Faces;
pub(crate) use looks::{About, Kit, Looks, Section};
pub(crate) use organise::Organising;
pub(crate) use print::Printing;
pub(crate) use retouch::Retouch;
pub(crate) use tools::{Purpose, Tool};
pub(crate) use viewer::{Viewer, Zoom};

mod cmd;
pub(crate) use cmd::{Cmd, Making};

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
    /// What the search asks for in plain words, if it does.
    pub asked: Option<asking::Asked>,
    pub sort: Sort,
    pub shown: Vec<usize>,
    /// How often what is shown was worked out, so the grid knows when to
    /// lay it out again.
    pub arranged: u64,
    pub looks: Looks,
    /// Whether quick or fine is wanted, step by step.
    pub pace: pace::Pace,
    /// Looking at photos still to be done, one kind after another.
    pub lined_up: VecDeque<Kind>,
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
    pub thumb_usage: Option<sin_imaging::thumbs::Usage>,
    pub large: folders::Large,
    /// The graphics card that draws edits, when one does.
    pub card: Option<String>,
    /// Each library's backup folders.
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
    /// The day it is, for "On this day" and `last summer`.
    pub today: time::Date,
    pub history: history::History,
    pub details: Option<Details>,
    pub asked_details: Option<(PathBuf, Develop)>,
    pub retouch: Retouch,
    pub faces: Faces,
    pub organising: Organising,
    /// What photos show, as named so far.
    pub things: sin_sight::things::Things,
    /// The words written in photos, as read so far.
    pub writing: sin_sight::writing::Writing,
    /// How sharp photos are and whether eyes are shut, as judged so far.
    pub qualities: sin_sight::quality::Qualities,
    /// The best photo of each burst, while bursts are shown.
    pub alikes: alikes::Alikes,
    pub best_shots: std::collections::BTreeSet<usize>,
    /// What the screen shows, for photos to be turned into.
    pub screen: colours::Colours,
    /// Where each photo looked at so far sits, to search by description.
    pub points: sin_sight::points::Points,
    /// Whether the search's words are read as a description.
    pub by_description: bool,
    /// Whether RAW+JPEG pairs and Live Photos show as separate files
    /// rather than one photo each.
    pub separate_pairs: bool,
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
    /// What was changed since reading the library began.
    pub(crate) changed: BTreeSet<reread::Change>,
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
    /// Short codes for what is typed often.
    pub codes: codes::Codes,
    /// Playing and trimming videos.
    pub video: video::Video,
    /// Sorting through photos one at a time, and what was sorted.
    pub sorting: Option<sorting::Sorting>,
    /// The dialog for a video of one person growing up.
    pub growing: growing::Growing,
    /// The album, keyword or person being given another name, if any.
    pub naming: Option<naming::Naming>,
    /// The picks being taken in, if any are.
    pub picking: Option<picks::Picking>,
    /// Whose birthday and relatives are being asked, if anyone's.
    pub relating: Option<relatives::Relating>,
    /// The file being made again, if any is.
    pub remaking: Option<remake::Remaking>,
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
            asked: None,
            sort: Sort::default(),
            shown: Vec::new(),
            arranged: 0,
            looks: Looks::default(),
            pace: pace::Pace::default(),
            lined_up: VecDeque::new(),
            highlights: None,
            selected: BTreeSet::new(),
            focus: None,
            anchor: None,
            viewer: None,
            thumb_size: 144.0,
            thumb_limit: THUMB_LIMIT,
            thumb_usage: None,
            large: folders::Large::default(),
            card: None,
            backups: backup::Backups::default(),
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
            today: time::Date::MIN,
            history: history::History::default(),
            details: None,
            asked_details: None,
            retouch: Retouch::default(),
            faces: Faces::default(),
            organising: Organising::default(),
            things: sin_sight::things::Things::default(),
            writing: sin_sight::writing::Writing::default(),
            qualities: sin_sight::quality::Qualities::default(),
            alikes: alikes::Alikes::default(),
            best_shots: std::collections::BTreeSet::new(),
            screen: colours::Colours::default(),
            points: sin_sight::points::Points::default(),
            by_description: false,
            separate_pairs: false,
            description: None,
            folders: Vec::new(),
            watching: Vec::new(),
            arriving: None,
            noticed: false,
            changed: BTreeSet::new(),
            printing: Printing::default(),
            collaging: Collaging::default(),
            slideshowing: slideshow::Slideshowing::default(),
            shares: Shares::default(),
            sharing: family::Asking::default(),
            copy_details: rights::CopyDetails::default(),
            templates: Vec::new(),
            codes: codes::Codes::default(),
            video: video::Video::default(),
            sorting: None,
            growing: growing::Growing::default(),
            naming: None,
            picking: None,
            relating: None,
            remaking: None,
        }
    }
}

impl Library {
    pub fn on(&mut self, msg: Msg) -> Vec<Cmd> {
        self.answer(msg).into_iter().chain(self.next_study()).collect()
    }

    fn browse_and_read(&mut self, msg: browse::Msg) -> Vec<Cmd> {
        self.browse(msg);
        self.read_search().into_iter().chain(self.read_pictures()).collect()
    }

    fn look_closer(&mut self, msg: viewer::Msg) -> Vec<Cmd> {
        self.no_command(|library| library.view(msg))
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

    /// The library's folder and the photo shown, when there are both.
    fn shown_entry(&self) -> Option<(PathBuf, &sin_catalog::Entry)> {
        let entry = self.current().and_then(|at| self.catalog.get(at))?;
        Some((self.root.clone()?, entry))
    }

    /// The photo whose details the info panel shows.
    pub fn current(&self) -> Option<usize> {
        self.viewer.as_ref().map(|v| v.at).or(self.focus)
    }
}

/// What each part of the library can be told, and the method that answers.
macro_rules! parts {
    ($($module:ident => $variant:ident, $answer:ident;)*) => {
        #[derive(Debug)]
        pub enum Msg {
            $($variant($module::Msg),)*
        }

        impl Library {
            fn answer(&mut self, msg: Msg) -> Vec<Cmd> {
                match msg {
                    $(Msg::$variant(msg) => self.$answer(msg),)*
                }
            }
        }

        $(impl From<$module::Msg> for Msg {
            fn from(msg: $module::Msg) -> Self {
                Self::$variant(msg)
            }
        })*
    };
}

parts! {
    load => Load, load;
    browse => Browse, browse_and_read;
    viewer => View, look_closer;
    edit => Edit, edit;
    tools => Tool, tool;
    retouch => Retouch, retouch;
    faces => Faces, faces;
    organise => Organise, organise;
    things => Things, things;
    writing => Writing, writing;
    judging => Judging, judging;
    colours => Colours, colours;
    print => Print, print;
    collage => Collage, collage;
    merge => Merge, merge;
    stitch => Stitch, stitch;
    prints => Prints, split_prints;
    slideshow => Slideshow, slideshow;
    growing => Growing, grow;
    backup => Backup, backup;
    share => Share, share;
    upload => Upload, upload;
    family => Family, family;
    describe => Describe, describe;
    folders => Folders, folders;
    rights => Rights, rights;
    video => Video, video;
    sorting => Sorting, sort_through;
    looks => Looks, look;
    pace => Pace, set_pace;
    studying => Studying, study;
    naming => Naming, naming;
    alikes => Alikes, alikes;
    relatives => Relatives, relate;
    codes => Codes, code;
    picks => Picks, pick;
    remake => Remake, remake;
}

/// A count and its noun, `one` for a single one and `many` otherwise.
fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
