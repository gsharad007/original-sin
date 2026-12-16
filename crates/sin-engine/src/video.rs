//! What a phone's or camera's video says of itself: when and where it was
//! taken, and on what.
//!
//! MP4, MOV, M4V and 3GP files keep this in their `moov` box. It is caught
//! as the file streams past to be hashed, so nothing is read twice and
//! videos inside a Takeout's zip parts are read the same way. Phones put
//! the box at either end of the file.
//!
//! iPhones write the moment with its offset from universal time
//! (`com.apple.quicktime.creationdate`), so the video's own clock is known
//! exactly. Other phones and cameras give only the universal time
//! (`mvhd`); which clock that is put on is worked out once every file has
//! been read, from the photos taken nearest to it (see `clocks`).

use std::collections::HashMap;
use std::sync::OnceLock;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::fmt::temporal::{Pieces, PiecesOffset};
use jiff::tz::TimeZone;
use sin_cast::SaturatingFrom;
use sin_core::{Camera, LiveId, LocalSecond, Place, UtcSecond};

/// The most a `moov` box may hold to be read: a long video's tables take a
/// few megabytes.
const MOST_MOOV: u64 = 64 << 20;
/// Seconds from 1904, where the clock of MOV and MP4 files starts, to 1970.
const FROM_1904: i64 = 2_082_844_800;
/// Times before 1971 are clocks never set.
const EARLIEST: i64 = 365 * 86_400;

/// Watches a file stream past for its `moov` box, skipping the rest.
#[derive(Debug, Default)]
pub(crate) struct Sniffer {
    header: Vec<u8>,
    skip: u64,
    keep: u64,
    moov: Vec<u8>,
    /// The `moov` box runs to the end of the file.
    to_end: bool,
    found: bool,
    /// Nothing more is wanted from the stream.
    over: bool,
}

impl Sniffer {
    pub(crate) fn feed(&mut self, mut chunk: &[u8]) {
        while !chunk.is_empty() && !self.over {
            chunk = if self.keep > 0 {
                self.keeping(chunk)
            } else if self.skip > 0 {
                self.skipping(chunk)
            } else {
                self.heading(chunk)
            };
        }
    }

    /// The `moov` box's body, once the stream has passed it.
    pub(crate) fn moov(self) -> Option<Vec<u8>> {
        (self.found || self.to_end).then_some(self.moov)
    }

    fn keeping<'a>(&mut self, chunk: &'a [u8]) -> &'a [u8] {
        let taken = usize::try_from(self.keep).map_or(chunk.len(), |keep| keep.min(chunk.len()));
        let (kept, rest) = chunk.split_at(taken);
        self.moov.extend_from_slice(kept);
        self.keep -= u64::saturating_from(taken);
        if self.keep == 0 {
            (self.found, self.over) = (true, true);
        }
        rest
    }

    fn skipping<'a>(&mut self, chunk: &'a [u8]) -> &'a [u8] {
        let passed = usize::try_from(self.skip).map_or(chunk.len(), |skip| skip.min(chunk.len()));
        self.skip -= u64::saturating_from(passed);
        chunk.split_at(passed).1
    }

    fn heading<'a>(&mut self, chunk: &'a [u8]) -> &'a [u8] {
        let need = if self.header.len() < 8 { 8 } else { 16 };
        let taken = (need - self.header.len()).min(chunk.len());
        let (head, rest) = chunk.split_at(taken);
        self.header.extend_from_slice(head);
        if self.header.len() == need {
            self.headed();
        }
        rest
    }

    /// A box's header is complete: keep the `moov` box, pass over others.
    fn headed(&mut self) {
        let Some(&[size, kind]) = self.header.as_chunks::<4>().0.first_chunk::<2>() else { return };
        let size = u32::from_be_bytes(size);
        if size == 1 && self.header.len() < 16 {
            return;
        }
        let large = self.header.get(8..16).and_then(|large| large.try_into().ok());
        let (size, head) = match size {
            0 => (u64::MAX, 8),
            1 => (u64::from_be_bytes(large.unwrap_or_default()), 16),
            n => (u64::from(n), 8),
        };
        self.header.clear();
        if size < head || !kind.iter().all(|&byte| byte.is_ascii_graphic() || byte == b' ') {
            self.over = true;
        } else if &kind == b"moov" {
            self.moov_of(size, head);
        } else {
            self.skip = size - head;
        }
    }

    /// Keeps the `moov` box's body, when it is not too big.
    const fn moov_of(&mut self, size: u64, head: u64) {
        self.to_end = size == u64::MAX;
        let body = if self.to_end { MOST_MOOV } else { size - head };
        if body == 0 || body > MOST_MOOV {
            self.over = true;
        }
        self.keep = body;
    }
}

/// What a video says of itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    pub local: Option<LocalSecond>,
    pub utc: Option<UtcSecond>,
    pub place: Option<Place>,
    pub camera: Option<Camera>,
    /// The identifier a Live Photo's video shares with its picture.
    pub live: Option<LiveId>,
}

/// This computer's time zone, looked up once.
pub(crate) fn here() -> &'static TimeZone {
    static ZONE: OnceLock<TimeZone> = OnceLock::new();
    ZONE.get_or_init(TimeZone::system)
}

/// What the `moov` box says. A time given only universally has no clock
/// time yet.
pub(crate) fn said(moov: &[u8]) -> Said {
    let user = child(moov, b"udta");
    let keys = apple_keys(moov);
    let key = |name: &str| keys.get(&format!("com.apple.quicktime.{name}")).map(String::as_str);
    let recorded = child(moov, b"mvhd").and_then(recorded);
    let (local, utc) = match key("creationdate").and_then(civil) {
        Some((local, Some(utc))) => (Some(local), Some(utc)),
        Some((local, None)) => (Some(local), recorded),
        None => (None, recorded),
    };
    let text = |kind: &[u8]| user.and_then(|user| child(user, kind)).and_then(user_text);
    let point = key("location.ISO6709").map(str::to_owned).or_else(|| text(b"\xa9xyz"));
    let located = || user.and_then(|user| child(user, b"loci")).and_then(loci);
    let camera = key("model").map(str::to_owned).or_else(|| text(b"\xa9mod"));
    Said {
        local,
        utc,
        place: point.as_deref().and_then(iso6709).or_else(located),
        camera: camera.as_deref().and_then(Camera::parse),
        live: key("content.identifier").and_then(LiveId::parse),
    }
}

/// The boxes inside `bytes`, each with its four-letter kind and its body.
fn boxes(bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
        let kind: [u8; 4] = rest.get(4..8)?.try_into().ok()?;
        let (size, head) = match size {
            0 => (rest.len(), 8),
            1 => (usize::try_from(u64::from_be_bytes(rest.get(8..16)?.try_into().ok()?)).ok()?, 16),
            n => (usize::try_from(n).ok()?, 8),
        };
        let body = rest.get(head..size)?;
        rest = rest.get(size..)?;
        Some((kind, body))
    })
}

fn child<'a>(bytes: &'a [u8], kind: &[u8]) -> Option<&'a [u8]> {
    boxes(bytes).find(|(found, _)| found.as_slice() == kind).map(|(_, body)| body)
}

/// When `mvhd` says the video was made, in universal time.
fn recorded(mvhd: &[u8]) -> Option<UtcSecond> {
    let seconds = match mvhd.first()? {
        0 => i64::from(u32::from_be_bytes(mvhd.get(4..8)?.try_into().ok()?)),
        1 => i64::try_from(u64::from_be_bytes(mvhd.get(4..12)?.try_into().ok()?)).ok()?,
        _ => return None,
    };
    let unix = seconds - FROM_1904;
    (unix > EARLIEST).then(|| UtcSecond::from_unix(unix))
}

/// How far ahead of universal time this zone's clocks were then, in
/// seconds.
pub(crate) fn offset_then(utc: UtcSecond, zone: &TimeZone) -> Option<i64> {
    let offset = zone.to_offset(Timestamp::from_second(utc.unix()).ok()?);
    Some(i64::from(offset.seconds()))
}

/// `2023-05-14T10:20:30-0700`: the clock's time, and the universal time
/// when an offset is given.
fn civil(text: &str) -> Option<(LocalSecond, Option<UtcSecond>)> {
    let pieces = Pieces::parse(text.trim()).ok()?;
    let at = DateTime::from_parts(pieces.date(), pieces.time()?);
    let clock = TimeZone::UTC.to_timestamp(at).ok()?.as_second();
    let offset = match pieces.offset() {
        Some(PiecesOffset::Zulu) => Some(0),
        Some(PiecesOffset::Numeric(numeric)) => Some(i64::from(numeric.offset().seconds())),
        _ => None,
    };
    let local = LocalSecond::from_unix(clock);
    Some((local, offset.map(|offset| UtcSecond::from_unix(clock - offset))))
}

/// The text in a user data box: a length, a language and the text, as MOV
/// files keep it, or a `data` box.
fn user_text(body: &[u8]) -> Option<String> {
    if let Some(data) = child(body, b"data") {
        return data_text(data);
    }
    let length = usize::from(u16::from_be_bytes(body.get(..2)?.try_into().ok()?));
    let text = body.get(4..4 + length)?;
    Some(String::from_utf8_lossy(text).trim_end_matches('\0').to_owned())
}

/// The text of a `data` box: after its type and locale.
fn data_text(data: &[u8]) -> Option<String> {
    Some(String::from_utf8_lossy(data.get(8..)?).trim_end_matches('\0').to_owned())
}

/// Apple's metadata: the names in `keys`, each with its value in `ilst`.
fn apple_keys(moov: &[u8]) -> HashMap<String, String> {
    let in_user = child(moov, b"udta").and_then(|user| child(user, b"meta"));
    let Some(meta) = child(moov, b"meta").or(in_user) else { return HashMap::new() };
    // WHY: MP4's meta starts with a version and flags; QuickTime's holds its boxes at once
    let meta = meta.strip_prefix(&[0, 0, 0, 0]).unwrap_or(meta);
    let names: Vec<String> = child(meta, b"keys")
        .and_then(|keys| keys.get(8..))
        .map(|entries| boxes(entries).map(|(_, name)| String::from_utf8_lossy(name).into()))
        .map(Iterator::collect)
        .unwrap_or_default();
    let Some(list) = child(meta, b"ilst") else { return HashMap::new() };
    boxes(list)
        .filter_map(|(index, item)| {
            let index = usize::try_from(u32::from_be_bytes(index)).ok()?.checked_sub(1)?;
            Some((names.get(index)?.clone(), data_text(child(item, b"data")?)?))
        })
        .collect()
}

/// A 3GPP `loci` box: a version, a language, a name and a role, then
/// longitude, latitude and altitude in sixteenths of sixteen bits.
fn loci(body: &[u8]) -> Option<Place> {
    let rest = body.get(6..)?;
    let rest = rest.get(rest.iter().position(|&byte| byte == 0)? + 2..)?;
    let fixed = |at: usize| {
        let raw = i32::from_be_bytes(rest.get(at..at + 4)?.try_into().ok()?);
        Some(f64::from(raw) / 65_536.0)
    };
    Place::try_new(fixed(4)?, fixed(0)?, fixed(8))
}

/// An ISO 6709 point such as `+37.7858-122.4064+010.000/`, in degrees or
/// in degrees and minutes (`+3747.15-12224.38/`).
fn iso6709(text: &str) -> Option<Place> {
    let mut parts = signed_parts(text.trim().trim_end_matches('/'));
    let latitude = degrees(&parts.next()?, 2)?;
    let longitude = degrees(&parts.next()?, 3)?;
    let altitude = parts.next().and_then(|part| part.parse().ok());
    Place::try_new(latitude, longitude, altitude)
}

/// The text split before each sign: `+1-2+3` gives `+1`, `-2`, `+3`.
fn signed_parts(text: &str) -> impl Iterator<Item = String> + '_ {
    text.match_indices(['+', '-']).filter_map(move |(at, _)| {
        let (sign, rest) = text.split_at_checked(at)?.1.split_at_checked(1)?;
        let rest = rest.split(['+', '-']).next().unwrap_or_default();
        let digits = rest.split(|c: char| c.is_ascii_alphabetic()).next().unwrap_or_default();
        Some(format!("{sign}{digits}"))
    })
}

/// A signed coordinate whose whole degrees take `width` digits, followed
/// by minutes and seconds when there are more.
fn degrees(part: &str, width: usize) -> Option<f64> {
    let negative = part.starts_with('-');
    let digits = part.trim_start_matches(['+', '-']);
    let whole = digits.find('.').unwrap_or(digits.len());
    let value: f64 = digits.parse().ok()?;
    let value = match whole.checked_sub(width)? {
        0 => value,
        2 => (value / 100.0).trunc() + (value % 100.0) / 60.0,
        4 => {
            let (degrees, rest) = ((value / 10_000.0).trunc(), value % 10_000.0);
            degrees + (rest / 100.0).trunc() / 60.0 + (rest % 100.0) / 3600.0
        }
        _ => return None,
    };
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests;
