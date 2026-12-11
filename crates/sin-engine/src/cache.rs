use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{
    Camera, ContentHash, Dimensions, Facts, LocalSecond, MediaKind, Person, Place, Said, UtcSecond,
    VisualHash,
};

use crate::listing::Item;
use crate::rewritten::Rewritten;

/// 3 added the universal time videos give; 4 what photos say of
/// themselves.
const VERSION: u32 = 5;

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
struct RecordThree {
    content: [u8; 32],
    local: Option<i64>,
    shape: Option<(u32, u32)>,
    camera: Option<String>,
    visual: Option<u64>,
    place: Option<(f64, f64, Option<f64>)>,
    utc: Option<i64>,
}

/// A version 3 scan's records, before photos said anything.
fn from_three(bytes: &[u8]) -> Option<Vec<(Key, Record)>> {
    let (_, entries) = postcard::take_from_bytes::<u32>(bytes).ok()?;
    let entries = postcard::from_bytes::<Vec<(Key, RecordThree)>>(entries).ok()?;
    let record = |old: RecordThree| {
        let RecordThree { content, local, shape, camera, visual, place, utc } = old;
        Record { content, local, shape, camera, visual, place, utc, said: None }
    };
    Some(entries.into_iter().map(|(key, old)| (key, record(old))).collect())
}

/// An older scan's videos, which read the same now but for the clock of
/// those giving only universal time: one put on this computer's clock then
/// is put on a clock again. Its photos are read again for what they say
/// and their clocks' offsets.
fn older(entries: Vec<(Key, Record)>) -> Vec<(Key, Record)> {
    let is_video = |key: &Key| {
        let extension = Path::new(&key.path).extension().and_then(|e| e.to_str());
        extension.and_then(MediaKind::from_extension) == Some(MediaKind::Video)
    };
    let guessed = |record: &Record| {
        let utc = record.utc.map(UtcSecond::from_unix);
        let here = utc.and_then(|utc| crate::video::offset_then(utc, crate::video::here()));
        record.local.zip(record.utc).zip(here).is_some_and(|((l, u), here)| l - u == here)
    };
    let kept = entries.into_iter().filter(|(key, _)| is_video(key));
    kept.map(|(key, record)| {
        let local = record.local.filter(|_| !guessed(&record));
        (key, Record { local, ..record })
    })
    .collect()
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
    folder.join(format!("{}.scan", &digest.to_hex()[..16]))
}

impl Cache {
    pub(crate) fn load(file: Option<&Path>) -> Self {
        let bytes = file.and_then(|path| fs::read(path).ok()).unwrap_or_default();
        let entries = match postcard::take_from_bytes::<u32>(&bytes) {
            Ok((VERSION, _)) => postcard::from_bytes::<Stored>(&bytes).ok().map(|s| s.entries),
            Ok((4, _)) => postcard::from_bytes::<Stored>(&bytes).ok().map(|s| older(s.entries)),
            Ok((3, _)) => from_three(&bytes).map(older),
            _ => None,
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

    /// A version 3 record, as postcard wrote it: the fields in order.
    #[derive(Serialize)]
    struct OldRecord {
        content: [u8; 32],
        local: Option<i64>,
        shape: Option<(u32, u32)>,
        camera: Option<String>,
        visual: Option<u64>,
        place: Option<(f64, f64, Option<f64>)>,
        utc: Option<i64>,
    }

    /// A version 3 scan of a photo and a video.
    fn version_three(folder: &Path) -> PathBuf {
        let file = folder.join("three");
        let record = || OldRecord {
            content: [5; 32],
            local: Some(9),
            shape: None,
            camera: None,
            visual: None,
            place: None,
            utc: Some(7),
        };
        let entries =
            vec![(key_of(&item("a.jpg", 1)), record()), (key_of(&item("clip.mp4", 1)), record())];
        fs::write(&file, postcard::to_stdvec(&(3u32, entries)).expect("encode")).expect("write");
        file
    }

    /// A version 3 scan keeps its videos; its photos are read again.
    #[test]
    fn a_version_three_scan_keeps_its_videos_and_forgets_its_photos() {
        let folder = tempfile::tempdir().expect("temp");
        let cache = Cache::load(Some(&version_three(folder.path())));
        let video = cache.lookup(&item("clip.mp4", 1)).expect("kept");
        let when = (Some(LocalSecond::from_unix(9)), Some(UtcSecond::from_unix(7)));
        assert_eq!((video.local, video.utc), when);
        assert!(cache.lookup(&item("a.jpg", 1)).is_none());
    }

    /// The cache as `version` stored these entries.
    fn stored_by(version: u32, entries: Vec<(Key, Record)>, file: &Path) -> Cache {
        let stored = Stored { version, entries };
        fs::write(file, postcard::to_stdvec(&stored).expect("encode")).expect("write");
        Cache::load(Some(file))
    }

    /// A version 4 scan kept a video given only in universal time on this
    /// computer's clock; that clock is worked out again now.
    #[test]
    fn a_version_four_scan_forgets_the_clocks_it_guessed() {
        let folder = tempfile::tempdir().expect("temp");
        let file = folder.path().join("four");
        let utc = UtcSecond::from_unix(1_700_000_000);
        let here = crate::video::offset_then(utc, crate::video::here()).expect("an offset");
        let video = |local: i64| Record {
            local: Some(utc.unix() + local),
            utc: Some(utc.unix()),
            ..record_of(&known("x"))
        };
        let entries = vec![
            (key_of(&item("guessed.mp4", 1)), video(here)),
            (key_of(&item("iphone.mov", 1)), video(here + 1800)),
            (key_of(&item("a.jpg", 1)), video(here)),
        ];
        let cache = stored_by(4, entries, &file);
        assert_eq!(cache.lookup(&item("guessed.mp4", 1)).expect("kept").local, None);
        let iphone = cache.lookup(&item("iphone.mov", 1)).expect("kept");
        assert_eq!(iphone.local, Some(LocalSecond::from_unix(utc.unix() + here + 1800)));
        assert!(cache.lookup(&item("a.jpg", 1)).is_none(), "photos are read again");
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
