use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{
    Camera, ContentHash, Dimensions, Facts, LiveId, LocalSecond, MediaKind, Person, Place, Said,
    UtcSecond, VisualHash,
};

use crate::listing::Item;
use crate::rewritten::Rewritten;

/// 3 added the universal time videos give; 4 what photos say of
/// themselves; 5 left out clocks worked out rather than read; 6 the
/// identifier a Live Photo's picture and video share.
const VERSION: u32 = 6;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Key {
    path: String,
    bytes: u64,
    modified: Option<i64>,
    crc: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    content: [u8; 32],
    local: Option<i64>,
    shape: Option<(u32, u32)>,
    camera: Option<String>,
    visual: Option<u64>,
    place: Option<(f64, f64, Option<f64>)>,
    utc: Option<i64>,
    said: Option<SaidRecord>,
    live: Option<[u8; 16]>,
}

/// What a photo says of itself, as the scan keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SaidRecord {
    stars: u8,
    rejected: bool,
    label: Option<String>,
    tags: Vec<String>,
    caption: Option<String>,
    people: Vec<(String, Option<[u16; 4]>)>,
    creator: Option<String>,
    copyright: Option<String>,
    edits: Vec<(String, String)>,
}

impl SaidRecord {
    fn of(said: &Said) -> Self {
        let people = said.people.iter().map(|p| (p.name.clone(), p.area)).collect();
        Self {
            stars: said.stars,
            rejected: said.rejected,
            label: said.label.clone(),
            tags: said.tags.clone(),
            caption: said.caption.clone(),
            people,
            creator: said.creator.clone(),
            copyright: said.copyright.clone(),
            edits: said.edits.clone(),
        }
    }

    fn said(&self) -> Said {
        let person =
            |(name, area): &(String, Option<[u16; 4]>)| Person { name: name.clone(), area: *area };
        Said {
            stars: self.stars,
            rejected: self.rejected,
            label: self.label.clone(),
            tags: self.tags.clone(),
            caption: self.caption.clone(),
            people: self.people.iter().map(person).collect(),
            creator: self.creator.clone(),
            copyright: self.copyright.clone(),
            edits: self.edits.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    entries: Vec<(Key, Record)>,
}

/// A record as version 3 kept it, before photos said anything.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
struct RecordThree {
    content: [u8; 32],
    local: Option<i64>,
    shape: Option<(u32, u32)>,
    camera: Option<String>,
    visual: Option<u64>,
    place: Option<(f64, f64, Option<f64>)>,
    utc: Option<i64>,
}

impl From<RecordThree> for Record {
    fn from(old: RecordThree) -> Self {
        let RecordThree { content, local, shape, camera, visual, place, utc } = old;
        Self { content, local, shape, camera, visual, place, utc, said: None, live: None }
    }
}

/// A record as versions 4 and 5 kept it, before Live Photo identifiers.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
struct RecordFive {
    content: [u8; 32],
    local: Option<i64>,
    shape: Option<(u32, u32)>,
    camera: Option<String>,
    visual: Option<u64>,
    place: Option<(f64, f64, Option<f64>)>,
    utc: Option<i64>,
    said: Option<SaidRecord>,
}

impl From<RecordFive> for Record {
    fn from(old: RecordFive) -> Self {
        let RecordFive { content, local, shape, camera, visual, place, utc, said } = old;
        Self { content, local, shape, camera, visual, place, utc, said, live: None }
    }
}

/// The entries of a scan stored as `R`, after its version.
fn entries_of<R: serde::de::DeserializeOwned>(bytes: &[u8]) -> Option<Vec<(Key, R)>> {
    let (_, entries) = postcard::take_from_bytes::<u32>(bytes).ok()?;
    postcard::from_bytes(entries).ok()
}

/// What an older scan still says: the videos too large to be a Live
/// Photo's, which are slow to read again and read the same now. Photos
/// and short videos are read again, for what photos say of themselves,
/// their clocks' offsets and the identifiers of Live Photos. Before
/// version 5 a video giving only universal time was kept on this
/// computer's clock; it is put on a clock again.
fn upgraded(version: u32, bytes: &[u8]) -> Option<Vec<(Key, Record)>> {
    let records: Vec<(Key, Record)> = match version {
        3 => entries_of::<RecordThree>(bytes)?.into_iter().map(|(k, r)| (k, r.into())).collect(),
        4 | 5 => entries_of::<RecordFive>(bytes)?.into_iter().map(|(k, r)| (k, r.into())).collect(),
        _ => return None,
    };
    let kept = records.into_iter().filter(|(key, _)| is_long_video(key));
    let zone = jiff::tz::TimeZone::system();
    let upgrade = |record| if version < 5 { unguessed(record, &zone) } else { record };
    Some(kept.map(|(key, record)| (key, upgrade(record))).collect())
}

fn is_long_video(key: &Key) -> bool {
    let extension = Path::new(&key.path).extension().and_then(|e| e.to_str());
    let is_video = extension.and_then(MediaKind::from_extension) == Some(MediaKind::Video);
    is_video && key.bytes > LiveId::MOST_VIDEO_BYTES
}

/// A record without the clock time it was given if that is exactly this
/// computer's clock then: what an older scan put a video on that gave
/// only universal time.
fn unguessed(record: Record, zone: &jiff::tz::TimeZone) -> Record {
    let utc = record.utc.map(UtcSecond::from_unix);
    let here = utc.and_then(|utc| crate::video::offset_then(utc, zone));
    let guessed = record.local.zip(record.utc).zip(here).is_some_and(|((l, u), h)| l - u == h);
    Record { local: record.local.filter(|_| !guessed), ..record }
}

#[derive(Debug, Default)]
pub(crate) struct Cache {
    entries: HashMap<Key, Record>,
    /// Photos this app wrote into, by their hash now.
    rewritten: Rewritten,
}

fn key_of(item: &Item) -> Key {
    Key {
        path: item.relative.to_string_lossy().replace('\\', "/"),
        bytes: item.bytes,
        modified: item.modified.map(sin_core::UtcSecond::unix),
        crc: item.crc,
    }
}

pub(crate) fn file_for(folder: &Path, root: &Path) -> PathBuf {
    let digest = blake3::hash(root.to_string_lossy().as_bytes());
    let hex = digest.to_hex();
    folder.join(format!("{}.scan", hex.get(..16).unwrap_or(&hex)))
}

impl Cache {
    pub(crate) fn load(file: Option<&Path>) -> Self {
        let bytes = file.and_then(|path| fs::read(path).ok()).unwrap_or_default();
        let entries = match postcard::take_from_bytes::<u32>(&bytes) {
            Ok((VERSION, _)) => postcard::from_bytes::<Stored>(&bytes).ok().map(|s| s.entries),
            Ok((version, _)) => upgraded(version, &bytes),
            Err(_) => None,
        };
        let rewritten = file.and_then(Path::parent).map(Rewritten::load).unwrap_or_default();
        Self { entries: entries.map(|e| e.into_iter().collect()).unwrap_or_default(), rewritten }
    }

    /// The hash a photo is known by: its first, if this app wrote into it.
    pub(crate) fn first(&self, content: ContentHash) -> ContentHash {
        self.rewritten.first(content)
    }

    pub(crate) fn lookup(&self, item: &Item) -> Option<Facts> {
        let record = self.entries.get(&key_of(item))?;
        Some(Facts {
            bytes: item.bytes,
            local: record.local.map(LocalSecond::from_unix),
            shape: record.shape.and_then(|(w, h)| Dimensions::try_new(w, h)),
            camera: record.camera.as_deref().and_then(Camera::parse),
            visual: record.visual.map(VisualHash::from_bits),
            place: record.place.and_then(|(lat, lon, alt)| Place::try_new(lat, lon, alt)),
            utc: record.utc.map(UtcSecond::from_unix),
            said: record.said.as_ref().map(|said| Box::new(said.said())),
            live: record.live.map(LiveId::from_bytes),
            ..Facts::bare(item.relative.clone(), item.kind, ContentHash::from_bytes(record.content))
        })
    }

    pub(crate) fn remembering(items: &[Item], facts: &[Facts]) -> Self {
        let by_path: HashMap<&Path, &Item> =
            items.iter().map(|item| (item.relative.as_path(), item)).collect();
        let entries = facts
            .iter()
            .filter_map(|f| Some((key_of(by_path.get(f.path())?), record_of(f))))
            .collect();
        Self { entries, rewritten: Rewritten::default() }
    }

    pub(crate) fn save(&self, file: &Path) -> std::io::Result<()> {
        let stored =
            Stored { version: VERSION, entries: self.entries.clone().into_iter().collect() };
        let bytes = postcard::to_stdvec(&stored).map_err(std::io::Error::other)?;
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let partial = file.with_extension("partial");
        fs::write(&partial, bytes)?;
        fs::rename(partial, file)
    }
}

fn record_of(facts: &Facts) -> Record {
    Record {
        content: *facts.content.as_bytes(),
        local: facts.local.filter(|_| !facts.clock_guessed).map(LocalSecond::unix),
        shape: facts.shape.map(|s| (s.width(), s.height())),
        camera: facts.camera.as_ref().map(|c| c.as_str().to_owned()),
        visual: facts.visual.map(VisualHash::bits),
        place: facts.place.map(|p| (p.latitude(), p.longitude(), p.altitude())),
        utc: facts.utc.map(UtcSecond::unix),
        said: facts.said.as_deref().map(SaidRecord::of),
        live: facts.live.map(LiveId::to_bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, bytes: u64) -> Item {
        Item {
            relative: PathBuf::from(name),
            kind: MediaKind::Photo,
            folder: PathBuf::new(),
            bytes,
            modified: Some(sin_core::UtcSecond::from_unix(1_700_000_000)),
            crc: 9,
        }
    }

    fn known(name: &str) -> Facts {
        Facts {
            bytes: 4321,
            local: LocalSecond::parse_exif("2024:03:15 10:20:30"),
            shape: Dimensions::try_new(640, 480),
            camera: Camera::parse("TestCam"),
            visual: Some(VisualHash::from_bits(0xABCD)),
            place: Place::try_new(51.5, -0.12, Some(35.0)),
            utc: Some(UtcSecond::from_unix(1_710_498_030)),
            said: Some(Box::new(Said {
                stars: 3,
                tags: vec!["Paris".to_owned()],
                people: vec![Person { name: "Ann".to_owned(), area: Some([1, 2, 3, 4]) }],
                ..Said::default()
            })),
            ..Facts::bare(PathBuf::from(name), MediaKind::Photo, ContentHash::from_bytes([5; 32]))
        }
    }

    fn saved(folder: &Path) -> PathBuf {
        let file = folder.join("scan");
        Cache::remembering(&[item("a.jpg", 4321)], &[known("a.jpg")]).save(&file).expect("save");
        file
    }

    #[test]
    fn a_saved_scan_comes_back_with_every_remembered_fact() {
        let folder = tempfile::tempdir().expect("temp");
        let cache = Cache::load(Some(&saved(folder.path())));
        let found = cache.lookup(&item("a.jpg", 4321)).expect("hit");
        let wanted = known("a.jpg");
        assert_eq!(found.content, wanted.content);
        assert_eq!(found.bytes, wanted.bytes);
        assert_eq!(found.local, wanted.local);
        assert_eq!(found.shape, wanted.shape);
        assert_eq!(found.camera, wanted.camera);
        assert_eq!(found.visual, wanted.visual);
        assert_eq!(found.place, wanted.place);
        assert_eq!((found.utc, found.path), (wanted.utc, wanted.path));
        assert_eq!(found.said, wanted.said);
    }

    #[test]
    fn a_changed_file_is_not_a_hit() {
        let folder = tempfile::tempdir().expect("temp");
        let cache = Cache::load(Some(&saved(folder.path())));
        assert!(cache.lookup(&item("a.jpg", 4322)).is_none());
        assert!(cache.lookup(&item("b.jpg", 4321)).is_none());
        let touched = Item { modified: None, ..item("a.jpg", 4321) };
        assert!(cache.lookup(&touched).is_none());
        let recompressed = Item { crc: 10, ..item("a.jpg", 4321) };
        assert!(cache.lookup(&recompressed).is_none());
    }

    #[test]
    fn a_missing_or_foreign_file_gives_an_empty_cache() {
        let folder = tempfile::tempdir().expect("temp");
        assert!(Cache::load(None).lookup(&item("a.jpg", 1)).is_none());
        assert!(Cache::load(Some(&folder.path().join("nope"))).lookup(&item("a.jpg", 1)).is_none());
        let junk = folder.path().join("junk");
        fs::write(&junk, b"definitely not postcard").expect("write");
        assert!(Cache::load(Some(&junk)).lookup(&item("a.jpg", 1)).is_none());
    }

    #[test]
    fn a_scan_stored_by_another_version_is_ignored() {
        let folder = tempfile::tempdir().expect("temp");
        let file = folder.path().join("old");
        let stale = Stored {
            version: VERSION + 1,
            entries: vec![(key_of(&item("a.jpg", 4321)), record_of(&known("a.jpg")))],
        };
        fs::write(&file, postcard::to_stdvec(&stale).expect("encode")).expect("write");
        assert!(Cache::load(Some(&file)).lookup(&item("a.jpg", 4321)).is_none());
    }

    /// Longer than any Live Photo's video.
    const LONG: u64 = LiveId::MOST_VIDEO_BYTES + 1;

    /// The cache as `version` stored these records.
    fn stored_by<R: Serialize>(version: u32, entries: Vec<(Key, R)>, file: &Path) -> Cache {
        fs::write(file, postcard::to_stdvec(&(version, entries)).expect("encode")).expect("write");
        Cache::load(Some(file))
    }

    /// A version 3 scan keeps its long videos; its photos and short videos
    /// are read again.
    #[test]
    fn a_version_three_scan_keeps_only_its_long_videos() {
        let folder = tempfile::tempdir().expect("temp");
        let record = || RecordThree {
            content: [5; 32],
            local: Some(9),
            shape: None,
            camera: None,
            visual: None,
            place: None,
            utc: Some(7),
        };
        let names = [("a.jpg", LONG), ("clip.mp4", LONG), ("live.mov", 3 << 20)];
        let entries = Vec::from(names.map(|(name, bytes)| (key_of(&item(name, bytes)), record())));
        let cache = stored_by(3, entries, &folder.path().join("three"));
        let video = cache.lookup(&item("clip.mp4", LONG)).expect("kept");
        let when = (Some(LocalSecond::from_unix(9)), Some(UtcSecond::from_unix(7)));
        assert_eq!((video.local, video.utc), when);
        assert!(cache.lookup(&item("a.jpg", LONG)).is_none());
        assert!(cache.lookup(&item("live.mov", 3 << 20)).is_none(), "maybe a Live Photo's");
    }

    /// A video giving only universal time, as version 4 or 5 kept it on a
    /// clock `ahead` seconds from it.
    fn video_five(ahead: i64) -> RecordFive {
        let utc = 1_700_000_000;
        let Record { content, shape, camera, visual, place, said, .. } = record_of(&known("x"));
        let (local, utc) = (Some(utc + ahead), Some(utc));
        RecordFive { content, local, shape, camera, visual, place, utc, said }
    }

    /// A version 4 scan kept a video given only in universal time on this
    /// computer's clock; that clock is worked out again now. Version 5
    /// kept no such clock, so the clocks it kept are the videos' own.
    #[test]
    fn a_version_four_scan_forgets_the_clocks_it_guessed() {
        let folder = tempfile::tempdir().expect("temp");
        let utc = UtcSecond::from_unix(1_700_000_000);
        let here =
            crate::video::offset_then(utc, &jiff::tz::TimeZone::system()).expect("an offset");
        let entries = || {
            let names = [("guessed.mp4", here), ("iphone.mov", here + 1800), ("a.jpg", here)];
            Vec::from(names.map(|(name, ahead)| (key_of(&item(name, LONG)), video_five(ahead))))
        };
        let four = stored_by(4, entries(), &folder.path().join("four"));
        assert_eq!(four.lookup(&item("guessed.mp4", LONG)).expect("kept").local, None);
        let iphone = four.lookup(&item("iphone.mov", LONG)).expect("kept");
        assert_eq!(iphone.local, Some(LocalSecond::from_unix(utc.unix() + here + 1800)));
        assert!(four.lookup(&item("a.jpg", LONG)).is_none(), "photos are read again");
        let five = stored_by(5, entries(), &folder.path().join("five"));
        let own = five.lookup(&item("guessed.mp4", LONG)).expect("kept").local;
        assert_eq!(own, Some(LocalSecond::from_unix(utc.unix() + here)));
    }

    #[test]
    fn a_live_photos_identifier_is_remembered() {
        let folder = tempfile::tempdir().expect("temp");
        let file = folder.path().join("scan");
        let id = LiveId::parse("8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F");
        let live = Facts { live: id, ..known("a.jpg") };
        Cache::remembering(&[item("a.jpg", 4321)], &[live]).save(&file).expect("save");
        assert_eq!(Cache::load(Some(&file)).lookup(&item("a.jpg", 4321)).expect("hit").live, id);
    }

    #[test]
    fn a_guessed_clock_is_not_remembered() {
        let guessed = Facts { clock_guessed: true, ..known("clip.mp4") };
        assert_eq!(record_of(&guessed).local, None);
        assert_eq!(record_of(&known("clip.mp4")).local, Some(1_710_498_030));
    }

    #[test]
    fn remembering_only_keeps_files_that_were_listed() {
        let cache = Cache::remembering(&[item("a.jpg", 1)], &[known("a.jpg"), known("ghost.jpg")]);
        assert!(cache.lookup(&item("a.jpg", 1)).is_some());
        assert!(cache.lookup(&item("ghost.jpg", 1)).is_none());
    }

    #[test]
    fn each_root_gets_its_own_cache_file() {
        let folder = Path::new("/cache");
        assert_ne!(file_for(folder, Path::new("/a")), file_for(folder, Path::new("/b")));
        assert_eq!(file_for(folder, Path::new("/a")), file_for(folder, Path::new("/a")));
    }
}
