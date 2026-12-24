use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{
    Camera, ContentHash, Dimensions, Facts, Fraction, LiveId, LocalSecond, MediaKind, Place,
    UtcSecond, VisualHash,
};

use crate::listing::Item;
use crate::rewritten::Rewritten;

mod older;
mod said;
mod shot;

use said::SaidRecord;
use shot::ShotRecord;

/// 3 added the universal time videos give; 4 what photos say of
/// themselves; 5 left out clocks worked out rather than read; 6 the
/// identifier a Live Photo's picture and video share; 7 the dates of
/// photos whose details are broken in part; 8 how far into its second a
/// photo was taken; 9 how the camera was set; 10 what every raw file says,
/// where before only those that are plain TIFF were read, and how big its
/// picture is rather than the small copy in it.
const VERSION: u32 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Key {
    path: String,
    bytes: u64,
    modified: Option<i64>,
    crc: u32,
}

/// What every scan since version 3 keeps of a file, first in each record;
/// a whole record in version 3.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Basics {
    content: [u8; 32],
    local: Option<i64>,
    shape: Option<(u32, u32)>,
    camera: Option<String>,
    visual: Option<u64>,
    place: Option<(f64, f64, Option<f64>)>,
    utc: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    basics: Basics,
    said: Option<SaidRecord>,
    live: Option<[u8; 16]>,
    fraction: Option<u16>,
    shot: Option<ShotRecord>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    entries: Vec<(Key, Record)>,
}

#[derive(Debug, Default)]
pub(crate) struct Cache {
    entries: HashMap<Key, Record>,
    /// The version that kept it, if an older one.
    older: Option<u32>,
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

/// The file a record was kept for; none if it is no photo or video.
fn item_of(key: &Key) -> Option<Item> {
    let relative: PathBuf = key.path.split('/').collect();
    let kind = MediaKind::from_extension(relative.extension()?.to_str()?)?;
    let folder = relative.parent().map(Path::to_path_buf).unwrap_or_default();
    let modified = key.modified.map(UtcSecond::from_unix);
    Some(Item { relative, kind, folder, bytes: key.bytes, modified, crc: key.crc })
}

pub(crate) fn file_for(folder: &Path, root: &Path) -> PathBuf {
    let digest = blake3::hash(root.to_string_lossy().as_bytes());
    let hex = digest.to_hex();
    folder.join(format!("{}.scan", hex.get(..16).unwrap_or(&hex)))
}

impl Cache {
    pub(crate) fn load(file: Option<&Path>) -> Self {
        let bytes = file.and_then(|path| fs::read(path).ok()).unwrap_or_default();
        let version = postcard::take_from_bytes::<u32>(&bytes);
        let older = version.as_ref().ok().map(|(version, _)| *version).filter(|v| *v < VERSION);
        let entries = match version {
            Ok((VERSION, _)) => postcard::from_bytes::<Stored>(&bytes).ok().map(|s| s.entries),
            Ok((version, _)) => older::upgraded(version, &bytes),
            Err(_) => None,
        };
        let rewritten = file.and_then(Path::parent).map(Rewritten::load).unwrap_or_default();
        let entries = entries.map(|e| e.into_iter().collect()).unwrap_or_default();
        Self { entries, older, rewritten }
    }

    /// Whether an older version kept a photo without all that is read of it
    /// now.
    pub(crate) fn lacks_details(&self, item: &Item) -> bool {
        let lacks = |version| version < 9 || MediaKind::is_raw(&item.relative);
        item.kind == MediaKind::Photo && self.older.is_some_and(lacks)
    }

    /// The hash a photo is known by: its first, if this app wrote into it.
    pub(crate) fn first(&self, content: ContentHash) -> ContentHash {
        self.rewritten.first(content)
    }

    pub(crate) fn lookup(&self, item: &Item) -> Option<Facts> {
        let Record { basics, said, live, fraction, shot } = self.entries.get(&key_of(item))?;
        Some(Facts {
            bytes: item.bytes,
            local: basics.local.map(LocalSecond::from_unix),
            fraction: fraction.map(Fraction::from_thousandths),
            shape: basics.shape.and_then(|(w, h)| Dimensions::try_new(w, h)),
            camera: basics.camera.as_deref().and_then(Camera::parse),
            visual: basics.visual.map(VisualHash::from_bits),
            place: basics.place.and_then(|(lat, lon, alt)| Place::try_new(lat, lon, alt)),
            utc: basics.utc.map(UtcSecond::from_unix),
            said: said.as_ref().map(|said| Box::new(said.said())),
            live: live.map(LiveId::from_bytes),
            shot: shot.as_ref().map(|shot| Box::new(shot.shot())),
            ..Facts::bare(item.relative.clone(), item.kind, ContentHash::from_bytes(basics.content))
        })
    }

    /// Every file kept, as it was when it was read.
    pub(crate) fn items(&self) -> Vec<(Item, Facts)> {
        let items = self.entries.keys().filter_map(item_of);
        items
            .filter_map(|item| {
                let facts = self.lookup(&item)?;
                Some((item.clone(), Facts { modified: item.modified, ..facts }))
            })
            .collect()
    }

    pub(crate) fn remembering(items: &[Item], facts: &[Facts]) -> Self {
        let by_path = items.iter().map(|item| (item.relative.as_path(), item));
        let by_path: HashMap<&Path, &Item> = by_path.collect();
        let entry = |f: &Facts| Some((key_of(by_path.get(f.path())?), record_of(f)));
        Self { entries: facts.iter().filter_map(entry).collect(), ..Self::default() }
    }

    pub(crate) fn save(&self, file: &Path) -> std::io::Result<()> {
        let entries = self.entries.clone().into_iter().collect();
        let stored = Stored { version: VERSION, entries };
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
    let basics = Basics {
        content: *facts.content.as_bytes(),
        local: facts.local.filter(|_| !facts.clock_guessed).map(LocalSecond::unix),
        shape: facts.shape.map(|s| (s.width(), s.height())),
        camera: facts.camera.as_ref().map(|c| c.as_str().to_owned()),
        visual: facts.visual.map(VisualHash::bits),
        place: facts.place.map(|p| (p.latitude(), p.longitude(), p.altitude())),
        utc: facts.utc.map(UtcSecond::unix),
    };
    Record {
        basics,
        said: facts.said.as_deref().map(SaidRecord::of),
        live: facts.live.map(LiveId::to_bytes),
        fraction: facts.fraction.map(Fraction::thousandths),
        shot: facts.shot.as_deref().map(ShotRecord::of),
    }
}

#[cfg(test)]
mod tests;
