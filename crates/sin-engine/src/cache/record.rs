//! What a scan keeps of each file, and what it is kept under.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::{
    Camera, ContentHash, Dimensions, Facts, Fraction, LiveId, LocalSecond, MediaKind, Place,
    UtcSecond, VisualHash,
};

use super::said::SaidRecord;
use super::shot::ShotRecord;
use crate::clock::Changed;
use crate::listing::Item;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct Key {
    pub(super) path: String,
    pub(super) bytes: u64,
    pub(super) modified: Option<i64>,
    pub(super) crc: u32,
}

/// What every scan since version 3 keeps of a file, first in each record;
/// a whole record in version 3.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Basics {
    pub(super) content: [u8; 32],
    pub(super) local: Option<i64>,
    pub(super) shape: Option<(u32, u32)>,
    pub(super) camera: Option<String>,
    pub(super) visual: Option<u64>,
    pub(super) place: Option<(f64, f64, Option<f64>)>,
    pub(super) utc: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Record {
    pub(super) basics: Basics,
    pub(super) said: Option<SaidRecord>,
    pub(super) live: Option<[u8; 16]>,
    pub(super) fraction: Option<u16>,
    pub(super) shot: Option<ShotRecord>,
    pub(super) clip: Option<[u8; 32]>,
    pub(super) cut_short: bool,
}

pub(super) fn text_of(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(super) fn key_of(item: &Item) -> Key {
    Key {
        path: text_of(&item.relative),
        bytes: item.bytes,
        modified: item.modified.map(Changed::nanos),
        crc: item.crc,
    }
}

/// The file a record was kept for; none if it is no photo or video.
pub(super) fn item_of(key: &Key, modified: Option<Changed>) -> Option<Item> {
    let relative: PathBuf = key.path.split('/').collect();
    let kind = MediaKind::from_extension(relative.extension()?.to_str()?)?;
    let folder = relative.parent().map(Path::to_path_buf).unwrap_or_default();
    Some(Item { relative, kind, folder, bytes: key.bytes, modified, crc: key.crc })
}

pub(super) fn facts_of(item: &Item, record: &Record) -> Facts {
    let Record { basics, said, live, fraction, shot, clip, cut_short } = record;
    Facts {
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
        clip: clip.map(ContentHash::from_bytes),
        cut_short: *cut_short,
        ..Facts::bare(item.relative.clone(), item.kind, ContentHash::from_bytes(basics.content))
    }
}

pub(super) fn record_of(facts: &Facts) -> Record {
    let basics = Basics {
        content: *facts.content.as_bytes(),
        local: facts.local.filter(|_| !facts.clock_guessed).map(LocalSecond::unix),
        shape: facts.shape.map(|s| (s.width(), s.height())),
        camera: facts.camera.as_ref().map(|c| c.name().to_owned()),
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
        clip: facts.clip.map(|clip| *clip.as_bytes()),
        cut_short: facts.cut_short,
    }
}
