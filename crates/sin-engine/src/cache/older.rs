//! Reads the scans older versions kept.

use std::path::Path;

use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;
use sin_core::{LiveId, MediaKind, UtcSecond};

use super::record::{Basics, Key, Record};
use super::said::SaidRecord;
use super::shot::ShotRecord;

impl From<Basics> for Record {
    fn from(basics: Basics) -> Self {
        RecordEleven { basics, said: None, live: None, fraction: None, shot: None }.into()
    }
}

/// A record as versions 4 and 5 kept it, before Live Photo identifiers.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
struct RecordFive {
    basics: Basics,
    said: Option<SaidRecord>,
}

impl From<RecordFive> for Record {
    fn from(RecordFive { basics, said }: RecordFive) -> Self {
        RecordEleven { basics, said, live: None, fraction: None, shot: None }.into()
    }
}

/// A record as versions 6 and 7 kept it, before fractions of a second.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
struct RecordSeven {
    basics: Basics,
    said: Option<SaidRecord>,
    live: Option<[u8; 16]>,
}

impl From<RecordSeven> for Record {
    fn from(RecordSeven { basics, said, live }: RecordSeven) -> Self {
        RecordEleven { basics, said, live, fraction: None, shot: None }.into()
    }
}

/// A record as version 8 kept it, before how cameras were set.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
struct RecordEight {
    basics: Basics,
    said: Option<SaidRecord>,
    live: Option<[u8; 16]>,
    fraction: Option<u16>,
}

impl From<RecordEight> for Record {
    fn from(RecordEight { basics, said, live, fraction }: RecordEight) -> Self {
        RecordEleven { basics, said, live, fraction, shot: None }.into()
    }
}

/// A record as versions 9 to 11 kept it, before the clips of motion photos.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
struct RecordEleven {
    basics: Basics,
    said: Option<SaidRecord>,
    live: Option<[u8; 16]>,
    fraction: Option<u16>,
    shot: Option<ShotRecord>,
}

impl From<RecordEleven> for Record {
    /// The look goes, so that the file is read again, for its fraction, its
    /// clip and whether it is whole, when next it is looked at.
    fn from(RecordEleven { basics, said, live, fraction, shot }: RecordEleven) -> Self {
        let basics = Basics { visual: None, ..basics };
        Self { basics, said, live, fraction, shot, clip: None, cut_short: false }
    }
}

/// The entries of a scan stored as `R`, as this version keeps them.
fn renewed<R: serde::de::DeserializeOwned + Into<Record>>(
    bytes: &[u8],
) -> Option<Vec<(Key, Record)>> {
    Some(entries_of::<R>(bytes)?.into_iter().map(|(key, record)| (key, record.into())).collect())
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
pub(super) fn upgraded(version: u32, bytes: &[u8]) -> Option<Vec<(Key, Record)>> {
    let records = match version {
        3 => renewed::<Basics>(bytes),
        4 | 5 => renewed::<RecordFive>(bytes),
        6 | 7 => renewed::<RecordSeven>(bytes),
        8 => renewed::<RecordEight>(bytes),
        9..=11 => renewed::<RecordEleven>(bytes),
        12 => renewed::<Record>(bytes),
        _ => None,
    }?;
    let zone = jiff::tz::TimeZone::system();
    let good = |(key, record): (Key, Record)| {
        let still = still_good(version, (&key, record), &zone)?;
        Some((key, still))
    };
    Some(records.into_iter().filter_map(good).collect())
}

/// What still counts of a record, if any of it.
fn still_good(
    version: u32,
    (key, record): (&Key, Record),
    zone: &jiff::tz::TimeZone,
) -> Option<Record> {
    match version {
        ..=5 if !is_long_video(key) => None,
        ..=4 => Some(unguessed(record, zone)),
        6 if !is_dated(&record) => None,
        _ => Some(record),
    }
}

/// Whether a file's date was read: before version 7 a photo went without
/// when any of its details were broken, so those are read again.
const fn is_dated(record: &Record) -> bool {
    record.basics.local.is_some() || record.basics.utc.is_some()
}

fn is_long_video(key: &Key) -> bool {
    let extension = Path::new(&key.path).extension().and_then(|e| e.to_str());
    let is_video = extension.and_then(MediaKind::from_extension) == Some(MediaKind::Video);
    is_video && key.bytes > LiveId::MOST_VIDEO_BYTES
}

/// A record without the clock time it was given if that is exactly this
/// computer's clock then: what an older scan put a video on that gave
/// only universal time.
fn unguessed(mut record: Record, zone: &jiff::tz::TimeZone) -> Record {
    let basics = &mut record.basics;
    let utc = basics.utc.map(UtcSecond::from_unix);
    let here = utc.and_then(|utc| crate::video::offset_then(utc, zone));
    let guessed = basics.local.zip(basics.utc).zip(here).is_some_and(|((l, u), h)| l - u == h);
    if guessed {
        basics.local = None;
    }
    record
}

#[cfg(test)]
mod tests;
