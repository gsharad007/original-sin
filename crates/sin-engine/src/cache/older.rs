//! Reads the scans older versions kept.

use std::path::Path;

use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;
use sin_core::{LiveId, MediaKind, UtcSecond};

use super::{Basics, Key, Record, SaidRecord};

impl From<Basics> for Record {
    fn from(basics: Basics) -> Self {
        Self { basics, said: None, live: None, fraction: None }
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
        Self { basics, said, live: None, fraction: None }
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
    /// The look goes, so that the file is read again, for its fraction,
    /// when next it is looked at.
    fn from(RecordSeven { basics, said, live }: RecordSeven) -> Self {
        Self { basics: Basics { visual: None, ..basics }, said, live, fraction: None }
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
pub(super) fn upgraded(version: u32, bytes: &[u8]) -> Option<Vec<(Key, Record)>> {
    if matches!(version, 6 | 7) {
        let records = entries_of::<RecordSeven>(bytes)?.into_iter().map(|(k, r)| (k, r.into()));
        return Some(records.filter(|(_, record)| version == 7 || is_dated(record)).collect());
    }
    let records: Vec<(Key, Record)> = match version {
        3 => entries_of::<Basics>(bytes)?.into_iter().map(|(k, r)| (k, r.into())).collect(),
        4 | 5 => entries_of::<RecordFive>(bytes)?.into_iter().map(|(k, r)| (k, r.into())).collect(),
        _ => return None,
    };
    let kept = records.into_iter().filter(|(key, _)| is_long_video(key));
    let zone = jiff::tz::TimeZone::system();
    let upgrade = |record| if version < 5 { unguessed(record, &zone) } else { record };
    Some(kept.map(|(key, record)| (key, upgrade(record))).collect())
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
