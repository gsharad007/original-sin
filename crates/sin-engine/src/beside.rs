//! What the files in a Takeout say of albums, people and favourites.

use std::path::Path;

use serde::Deserialize;
use serde::de::IgnoredAny;
use sin_core::{Extras, Google, MediaKind, UtcSecond, untitled};

use crate::sidecar::{self, Stamp};

/// The parts of a photo's file that say who is on it and tell it from
/// others. Read apart from the rest, so that one odd value there loses no
/// date.
#[derive(Default, Deserialize)]
struct RawTold {
    title: Option<String>,
    #[serde(rename = "photoTakenTime")]
    taken: Option<Stamp>,
    #[serde(default)]
    favorited: bool,
    #[serde(default)]
    people: Vec<RawPerson>,
}

#[derive(Deserialize)]
struct RawPerson {
    #[serde(default)]
    name: String,
}

/// The file of an album. Notes in Google Keep have a title too, but none
/// of the rest.
#[derive(Deserialize)]
struct RawAlbum {
    title: Option<String>,
    access: Option<IgnoredAny>,
    date: Option<IgnoredAny>,
    enrichments: Option<IgnoredAny>,
    /// Where exports before 2019 put all of it.
    #[serde(rename = "albumData")]
    data: Option<Box<Self>>,
}

/// The file of an album in exports that say little more of it than its title,
/// which other files may have too.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTitle {
    title: String,
    #[serde(rename = "description")]
    _description: Option<IgnoredAny>,
    #[serde(rename = "sharedAlbumComments")]
    _comments: Option<IgnoredAny>,
}

/// A photo's name before it was exported and when it was taken, which tell
/// it from others.
pub(crate) type Shot = (String, UtcSecond);

/// What a photo's file says of it besides when it was taken.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Told {
    pub shot: Option<Shot>,
    pub extras: Extras,
}

/// What a file in a Takeout is about.
#[derive(Debug, PartialEq)]
pub(crate) enum Beside {
    /// The album its folder is, by title.
    Album(String),
    Photo(Told),
}

/// The words Google puts before the year to name the folder of a year.
const YEARS: [&str; 9] = [
    "Photos from ",
    "Photos de ",
    "Fotos von ",
    "Fotos aus ",
    "Fotos de ",
    "Fotos del ",
    "Foto del ",
    "Foto's uit ",
    "Foton fr\u{e5}n ",
];

/// Whether an album of this title is only the photos of a year.
fn is_year(title: &str) -> bool {
    YEARS
        .iter()
        .filter_map(|words| title.strip_prefix(words))
        .any(|year| year.len() == 4 && year.bytes().all(|digit| digit.is_ascii_digit()))
}

/// What the photo's file says of it besides when it was taken.
pub(crate) fn told(json: &str) -> Told {
    let raw: RawTold = serde_json::from_str(json).unwrap_or_default();
    let names = raw.people.iter().map(|person| person.name.trim()).filter(|name| !name.is_empty());
    let Google { place, caption, .. } = sidecar::parse(json);
    Told {
        shot: raw.title.zip(raw.taken.and_then(Stamp::second)),
        extras: Extras { place, caption, ..Extras::new(raw.favorited, names, []) },
    }
}

/// The longest name Google gives whole: a longer one is cut.
const WHOLE: usize = 40;

/// Whether the file is of a photo that was called as `media` is, but for
/// the ending: only then may a name that says no ending be about it.
pub(crate) fn tells_of(json: &str, media: &Path) -> bool {
    let media = &media.file_name().unwrap_or_default().to_string_lossy();
    let (Some((title, _)), Some((name, _))) = (told(json).shot, untitled(media)) else {
        return false;
    };
    let (title, given) = parted(&title);
    let is_its = given.is_none() || given == parted(media).1;
    let (title, name) = (letters(title), letters(&name));
    is_its && (title == name || (name.chars().count() >= WHOLE && title.starts_with(&name)))
}

/// A name without the ending of a photo or video, and that ending.
fn parted(name: &str) -> (&str, Option<String>) {
    let parts = name.rsplit_once('.').map(|(stem, ending)| (stem, ending.to_lowercase()));
    let known = parts.filter(|(_, ending)| MediaKind::from_extension(ending).is_some());
    known.map_or((name, None), |(stem, ending)| (stem, Some(ending)))
}

/// The letters and digits alone, as Google replaces others in names.
fn letters(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// What a file that is beside no photo is about, if an album or a photo. One
/// that says only a title is about an album if it is where the file of one
/// is, and named as such.
pub(crate) fn beside(json: &str, is_albums: bool) -> Option<Beside> {
    let told = told(json);
    if told.shot.is_some() {
        return Some(Beside::Photo(told));
    }
    let title = album(json).or_else(|| title_alone(json).filter(|_| is_albums))?;
    let title = title.trim();
    (!title.is_empty() && !is_year(title)).then(|| Beside::Album(title.to_owned()))
}

/// The title of the album the file is about, if it is about one.
fn album(json: &str) -> Option<String> {
    let mut raw: RawAlbum = serde_json::from_str(json).ok()?;
    let album = raw.data.take().map_or(raw, |data| *data);
    album.access.or(album.date).or(album.enrichments).and(album.title)
}

fn title_alone(json: &str) -> Option<String> {
    serde_json::from_str(json).ok().map(|raw: RawTitle| raw.title)
}

#[cfg(test)]
mod tests;
