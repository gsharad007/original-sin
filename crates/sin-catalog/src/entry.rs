use std::path::Path;

use sin_core::{Facts, MediaKind, Place};
use time::Date;

use crate::held::Held;
use crate::meta::{Flag, Meta, Tag};
use crate::quality::Quality;
use crate::when::{Days, When, iso_text};

/// Room enough for what is said of most photos.
const HAYSTACK: usize = 256;

/// The town and country a photo was taken in.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlaceName {
    /// The town.
    pub city: String,
    /// The country; empty if not known.
    pub country: String,
}

impl PlaceName {
    /// The town and the country, as `Paris, France`.
    #[must_use]
    pub fn label(&self) -> String {
        if self.country.is_empty() {
            self.city.clone()
        } else {
            format!("{}, {}", self.city, self.country)
        }
    }
}

/// One photo or video in the library: what the file says, plus what the user said.
#[derive(Clone, Debug)]
pub struct Entry {
    /// What was read from the file.
    pub facts: Held<Facts>,
    /// What the user keeps about it.
    pub meta: Held<Meta>,
    /// The town and country of its place, if known.
    pub place_name: Option<Held<PlaceName>>,
    /// Words for what the photo shows, as a model on this computer named
    /// them; never written anywhere but the cache.
    pub things: Vec<String>,
    /// Words written in the photo, as a model on this computer read them;
    /// never written anywhere but the cache.
    pub writing: Vec<String>,
    /// How sharp the photo is and whether eyes in it are shut, as judged
    /// on this computer; never written anywhere but the cache.
    pub quality: Option<Quality>,
    /// Which virtual copy of its file this is: 0 for the photo itself, 1
    /// and up for copies that keep edits of their own in a sidecar of
    /// their own.
    pub copy: u16,
}

impl Entry {
    /// A photo of these facts and this record, nothing else known of it.
    #[must_use]
    pub fn new(facts: impl Into<Held<Facts>>, meta: impl Into<Held<Meta>>) -> Self {
        Self {
            facts: facts.into(),
            meta: meta.into(),
            place_name: None,
            things: Vec::new(),
            writing: Vec::new(),
            quality: None,
            copy: 0,
        }
    }

    /// A virtual copy of the photo, numbered `copy`, with `meta` of its
    /// own; what was found in the file it shares.
    #[must_use]
    pub fn copied(&self, copy: u16, meta: impl Into<Held<Meta>>) -> Self {
        Self { meta: meta.into(), copy, ..self.clone() }
    }

    /// Whether the user rejected it.
    #[must_use]
    pub fn is_rejected(&self) -> bool {
        self.meta.flag == Flag::Rejected
    }

    /// Whether a phone threw it away, as its name says: it is shown among
    /// what was thrown away and nowhere else.
    #[must_use]
    pub fn is_trashed(&self) -> bool {
        self.facts.is_trashed()
    }

    /// Whether this is a virtual copy rather than the photo itself.
    #[must_use]
    pub const fn is_copy(&self) -> bool {
        self.copy > 0
    }

    /// The file, relative to the library.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.facts.path
    }

    /// The file's name, and which copy for a virtual copy.
    #[must_use]
    pub fn name(&self) -> String {
        let name = self.facts.path.file_name().map(|n| n.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        if self.is_copy() { format!("{name} (copy {})", self.copy) } else { name }
    }

    /// The [name](Self::name) in small letters, which photos are put in order
    /// by.
    pub(crate) fn lowered_name(&self) -> String {
        if self.is_copy() {
            return self.name().to_lowercase();
        }
        let name = self.facts.path.file_name().unwrap_or_default();
        name.to_string_lossy().to_lowercase()
    }

    /// The folder it is in, relative to the library.
    #[must_use]
    pub fn folder(&self) -> &Path {
        self.facts.path.parent().unwrap_or_else(|| Path::new(""))
    }

    /// When the photo was taken by its own clock: what the user said of it,
    /// if anything, else the camera's time.
    #[must_use]
    pub fn when(&self) -> Option<When> {
        self.meta.taken.or_else(|| self.facts.local.map(When::At))
    }

    /// The moment the photo was taken by its own clock, if it is known.
    #[must_use]
    pub fn local(&self) -> Option<sin_core::LocalSecond> {
        self.when().and_then(When::moment)
    }

    /// When it was taken, where the user knows only roughly.
    #[must_use]
    pub fn roughly(&self) -> Option<When> {
        self.meta.taken.filter(|when| when.moment().is_none())
    }

    /// Seconds when the photo was taken: by its own clock where known, else
    /// by the universal time its metadata gave; never the file's date.
    pub fn taken(&self) -> Option<i64> {
        let utc = || self.facts.utc.filter(|_| self.meta.taken.is_none());
        let local = self.local().map(sin_core::LocalSecond::unix);
        local.or_else(|| utc().map(sin_core::UtcSecond::unix))
    }

    /// The day it was taken, if that is known: the user's correction if
    /// any, else as the file says.
    #[must_use]
    pub fn date(&self) -> Option<Date> {
        self.days().filter(|(from, to)| from == to).map(|(day, _)| day)
    }

    /// The first and the last of the days it may have been taken on, the
    /// same one where the day is known.
    pub fn days(&self) -> Option<Days> {
        let said = self.meta.taken.and_then(When::days);
        said.or_else(|| self.facts.calendar_date().map(|day| (day, day)))
    }

    /// The day it was taken, as `YYYY-MM-DD`.
    #[must_use]
    pub fn iso_date(&self) -> Option<String> {
        self.date().map(iso_text)
    }

    /// The day it was taken as `YYYY-MM-DD`, or what is known of it, such as
    /// `June 1987`.
    #[must_use]
    pub fn when_text(&self) -> Option<String> {
        self.roughly().map(|when| when.to_string()).or_else(|| self.iso_date())
    }

    /// Seconds used to order the timeline; the camera's wall clock when known,
    /// and the first it may have been where the day is not.
    #[must_use]
    pub fn moment(&self) -> Option<i64> {
        self.when()
            .map(|when| when.start().unix())
            .or_else(|| self.facts.stamp().map(sin_core::UtcSecond::unix))
    }

    /// Where it was taken: the user's place if any, else the file's.
    #[must_use]
    pub fn place(&self) -> Option<Place> {
        self.meta.place.or(self.facts.place)
    }

    /// Its caption, if it was given one.
    #[must_use]
    pub fn caption(&self) -> Option<&str> {
        self.meta.caption.as_deref()
    }

    /// The camera that took it, in lower case.
    pub fn camera(&self) -> Option<&str> {
        self.facts.camera.as_ref().map(sin_core::Camera::as_str)
    }

    /// The camera that took it, as the camera spells its name.
    #[must_use]
    pub fn camera_name(&self) -> Option<&str> {
        self.facts.camera.as_ref().map(sin_core::Camera::name)
    }

    /// Whether the camera of this name took it, in any case.
    #[must_use]
    pub fn is_taken_with(&self, name: &str) -> bool {
        self.facts.camera.as_ref().is_some_and(|camera| camera.is_named(name))
    }

    /// The lens that took it.
    #[must_use]
    pub fn lens(&self) -> Option<&str> {
        self.facts.shot.as_deref()?.lens.as_deref()
    }

    /// Whether it is a video.
    #[must_use]
    pub fn is_video(&self) -> bool {
        self.facts.kind == MediaKind::Video
    }

    /// Everything a free-text search looks through, lower-cased.
    pub fn haystack(&self) -> String {
        let path = self.facts.path.to_string_lossy();
        let place = self.place_name.as_ref().map(|name| name.label());
        let meta = &self.meta;
        let said = [Some(&*path), self.caption(), meta.note.as_deref()].into_iter();
        let named = meta.tags.iter().map(Tag::as_str).chain(meta.people.iter().map(|f| &*f.name));
        let taken = [place.as_deref(), self.camera(), self.lens()].into_iter();
        let read = self.things.iter().chain(&self.writing).map(String::as_str);
        let mut words = String::with_capacity(HAYSTACK);
        for word in said.flatten().chain(named).chain(taken.flatten()).chain(read) {
            words.push_str(word);
            words.push('\n');
        }
        if !words.is_ascii() {
            return words.to_lowercase();
        }
        words.make_ascii_lowercase();
        words
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_core::{Camera, ContentHash, LocalSecond, UtcSecond};

    use super::*;

    fn entry() -> Entry {
        let facts = Facts {
            camera: Camera::parse("Pixel 8"),
            place: Place::try_new(1.0, 1.0, None),
            modified: Some(UtcSecond::from_unix(86_400)),
            ..Facts::bare(
                PathBuf::from("2024/beach.jpg"),
                MediaKind::Photo,
                ContentHash::from_bytes([0; 32]),
            )
        };
        Entry::new(facts, Meta::default())
    }

    #[test]
    fn photos_are_put_in_order_by_their_names_whatever_their_letters() {
        let mut entry = entry();
        entry.facts.path = PathBuf::from("2024/Beach Day.JPG");
        assert_eq!(entry.lowered_name(), "beach day.jpg");
        entry.copy = 2;
        assert_eq!(entry.lowered_name(), entry.name().to_lowercase());
        assert!(entry.lowered_name().ends_with("(copy 2)"));
    }

    #[test]
    fn an_entry_falls_back_from_its_own_metadata_to_the_file() {
        let mut entry = entry();
        assert_eq!(entry.caption(), None);
        assert_eq!(entry.place(), Place::try_new(1.0, 1.0, None));
        entry.meta.caption = Some("mine".into());
        entry.meta.place = Place::try_new(2.0, 2.0, None);
        assert_eq!(entry.caption(), Some("mine"));
        assert_eq!(entry.place(), Place::try_new(2.0, 2.0, None));
    }

    #[test]
    fn dates_prefer_the_camera_clock() {
        let mut entry = entry();
        assert_eq!(entry.iso_date().as_deref(), Some("1970-01-02"));
        assert_eq!(entry.moment(), Some(86_400));
        entry.facts.local = LocalSecond::parse_exif("2024:03:15 10:00:00");
        assert_eq!(entry.iso_date().as_deref(), Some("2024-03-15"));
    }

    #[test]
    fn names_folders_and_kinds_come_from_the_path() {
        let entry = entry();
        assert_eq!(entry.name(), "beach.jpg");
        assert_eq!(entry.folder(), Path::new("2024"));
        assert!(!entry.is_video());
        assert_eq!(entry.camera(), Some("pixel 8"));
    }

    #[test]
    fn a_virtual_copy_shares_the_file_and_keeps_its_own_details() {
        let photo = entry();
        let copy = photo.copied(2, Meta { favorite: true, ..Meta::default() });
        assert_eq!(copy.name(), "beach.jpg (copy 2)");
        assert_eq!((copy.path(), copy.facts.content), (photo.path(), photo.facts.content));
        assert!(copy.is_copy() && copy.meta.favorite && !photo.is_copy() && !photo.meta.favorite);
    }

    #[test]
    fn the_haystack_holds_every_searchable_word() {
        let mut entry = entry();
        entry.meta.caption = Some("At the Lake".into());
        entry.meta.tags.extend(Tag::parse("Sea/Waves"));
        entry.place_name = Some(PlaceName { city: "Nice".into(), country: "France".into() }.into());
        let hay = entry.haystack();
        for word in ["beach.jpg", "sea/waves", "nice, france", "pixel 8", "at the lake"] {
            assert!(hay.contains(word), "{word}");
        }
        entry.meta.note = Some("\u{c9}t\u{c9}".into());
        assert!(entry.haystack().contains("\u{e9}t\u{e9}"), "letters of any language");
        assert_eq!(
            PlaceName { city: "Atlantis".into(), country: String::new() }.label(),
            "Atlantis"
        );
    }
}
