//! Raw files for tests, written a byte at a time: TIFF directories with
//! any tags, DNGs whose sensor data is stored as it is or as lossless
//! JPEG, and raw files in cameras' own formats.

use sin_cast::SaturatingFrom;

/// A tag's values, of one TIFF type.
#[derive(Clone, Debug)]
pub enum Value {
    /// ASCII text, ended by a nul.
    Text(String),
    /// Bytes.
    Bytes(Vec<u8>),
    /// Bytes of no stated type.
    Undefined(Vec<u8>),
    /// Unsigned 16-bit numbers.
    Shorts(Vec<u16>),
    /// Unsigned 32-bit numbers.
    Longs(Vec<u32>),
    /// Fractions of unsigned 32-bit numbers, top over bottom.
    Rationals(Vec<(u32, u32)>),
    /// Signed 16-bit numbers.
    SignedShorts(Vec<i16>),
    /// Signed 32-bit numbers.
    SignedLongs(Vec<i32>),
    /// Fractions of signed 32-bit numbers, top over bottom.
    SignedRationals(Vec<(i32, i32)>),
    /// 32-bit floating point numbers.
    Floats(Vec<f32>),
    /// 64-bit floating point numbers.
    Doubles(Vec<f64>),
    /// Any type, count and bytes, for files that are wrong.
    Other(u16, u32, Vec<u8>),
}

impl Value {
    /// The type, the count and the bytes, in the file's order.
    fn encoded(&self, big: bool) -> (u16, u32, Vec<u8>) {
        if let Self::Other(kind, count, bytes) = self {
            return (*kind, *count, bytes.clone());
        }
        let (kind, count, words, width) = self.words();
        let bytes = words.iter().flat_map(|&word| {
            if big {
                word.to_be_bytes().get(8 - width..).unwrap_or_default().to_vec()
            } else {
                word.to_le_bytes().get(..width).unwrap_or_default().to_vec()
            }
        });
        (kind, u32::try_from(count).unwrap_or(u32::MAX), bytes.collect())
    }

    /// The type, the count, each value's words and their size in bytes.
    fn words(&self) -> (u16, usize, Vec<u64>, usize) {
        match self {
            Self::Text(text) => {
                let bytes: Vec<u8> = text.bytes().chain([0]).collect();
                (2, bytes.len(), each(&bytes, u64::from), 1)
            }
            Self::Bytes(v) => (1, v.len(), each(v, u64::from), 1),
            Self::Undefined(v) | Self::Other(_, _, v) => (7, v.len(), each(v, u64::from), 1),
            Self::Shorts(v) => (3, v.len(), each(v, u64::from), 2),
            Self::Longs(v) => (4, v.len(), each(v, u64::from), 4),
            Self::Rationals(v) => (5, v.len(), pairs(v, |v| v), 4),
            other => other.signed_words(),
        }
    }

    /// The kind, count, words and width of signed and floating values;
    /// nothing for the kinds above.
    fn signed_words(&self) -> (u16, usize, Vec<u64>, usize) {
        match self {
            Self::SignedShorts(v) => (8, v.len(), each(v, |v| u64::from(v.cast_unsigned())), 2),
            Self::SignedLongs(v) => (9, v.len(), each(v, |v| u64::from(v.cast_unsigned())), 4),
            Self::SignedRationals(v) => (10, v.len(), pairs(v, i32::cast_unsigned), 4),
            Self::Floats(v) => (11, v.len(), each(v, |v| u64::from(v.to_bits())), 4),
            Self::Doubles(v) => (12, v.len(), each(v, f64::to_bits), 8),
            _ => (7, 0, Vec::new(), 1),
        }
    }
}

fn each<T: Copy>(values: &[T], word: impl Fn(T) -> u64) -> Vec<u64> {
    values.iter().map(|&v| word(v)).collect()
}

fn pairs<T: Copy>(values: &[(T, T)], word: impl Fn(T) -> u32) -> Vec<u64> {
    values.iter().flat_map(|&(a, b)| [u64::from(word(a)), u64::from(word(b))]).collect()
}

/// A TIFF file being written: its header, then blobs and directories.
pub struct Tiff {
    big: bool,
    bytes: Vec<u8>,
}

impl Tiff {
    /// An empty file with its header: big-endian when `big`, else
    /// little-endian.
    #[must_use]
    pub fn new(big: bool) -> Self {
        let mut bytes = if big { b"MM\0\x2a".to_vec() } else { b"II\x2a\0".to_vec() };
        bytes.extend([0; 4]);
        Self { big, bytes }
    }

    const fn four(&self, v: u32) -> [u8; 4] {
        if self.big { v.to_be_bytes() } else { v.to_le_bytes() }
    }

    /// Bytes added on a word boundary, and where they start.
    pub fn blob(&mut self, data: &[u8]) -> u32 {
        if self.bytes.len() % 2 == 1 {
            self.bytes.push(0);
        }
        let at = u32::try_from(self.bytes.len()).unwrap_or(u32::MAX);
        self.bytes.extend(data);
        at
    }

    /// Canon's CR2: the header, then Canon's mark and version.
    #[must_use]
    pub fn cr2() -> Self {
        let mut file = Self::new(false);
        file.bytes.extend(b"CR\x02\0\0\0\0\0");
        file
    }

    /// A directory with these tags, pointing on to `next`, and where it is.
    pub fn directory(&mut self, entries: &[(u16, Value)], next: u32) -> u32 {
        let body = self.directory_bytes(entries, next);
        self.blob(&body)
    }

    /// A directory's bytes, its values that do not fit in it already in
    /// the file, for a test to place where it likes.
    pub fn directory_bytes(&mut self, entries: &[(u16, Value)], next: u32) -> Vec<u8> {
        let mut sorted = entries.to_vec();
        sorted.sort_by_key(|(tag, _)| *tag);
        let fields: Vec<_> = sorted.iter().map(|(tag, value)| (*tag, self.field(value))).collect();
        let two = |v: u16| if self.big { v.to_be_bytes() } else { v.to_le_bytes() };
        let mut body = two(u16::try_from(fields.len()).unwrap_or(u16::MAX)).to_vec();
        for (tag, (kind, count, field)) in fields {
            body.extend(two(tag));
            body.extend(two(kind));
            body.extend(self.four(count));
            body.extend(field);
        }
        body.extend(self.four(next));
        body
    }

    /// A tag's type, count and four bytes: its values, or where they are.
    fn field(&mut self, value: &Value) -> (u16, u32, [u8; 4]) {
        let (kind, count, data) = value.encoded(self.big);
        if data.len() <= 4 {
            let mut field = [0; 4];
            field.iter_mut().zip(&data).for_each(|(slot, byte)| *slot = *byte);
            return (kind, count, field);
        }
        let at = self.blob(&data);
        (kind, count, self.four(at))
    }

    /// The file, starting at the directory at `first`.
    #[must_use]
    pub fn finished(mut self, first: u32) -> Vec<u8> {
        let at = self.four(first);
        self.bytes.iter_mut().skip(4).zip(at).for_each(|(slot, byte)| *slot = byte);
        self.bytes
    }
}

/// The colours of a 2 by 2 filter of red, green, green and blue, row by row.
pub const RGGB: [u8; 4] = [0, 1, 1, 2];

/// sRGB from XYZ, so a camera with this matrix sees in sRGB's colours.
const SRGB_FROM_XYZ: [[f64; 3]; 3] = [
    [3.240_454_2, -1.537_138_5, -0.498_531_4],
    [-0.969_266_0, 1.876_010_8, 0.041_556_0],
    [0.055_643_4, -0.204_025_9, 1.057_225_2],
];

/// A DNG being made: the main directory's tags, the sensor directory's,
/// and the pieces of sensor data, in strips or tiles.
#[derive(Clone, Debug)]
pub struct Dng {
    /// Whether the file is big-endian.
    pub big: bool,
    /// The main directory's tags.
    pub main: Vec<(u16, Value)>,
    /// The sensor directory's tags.
    pub raw: Vec<(u16, Value)>,
    /// The sensor data, one piece a strip or a tile.
    pub pieces: Vec<Vec<u8>>,
    /// Whether the pieces are tiles rather than strips.
    pub tiled: bool,
}

/// The tags of a sensor's directory: the full picture, `width` by
/// `height` readings of `bits` each kept by `compression`, under a two by
/// two filter of `pattern`.
#[must_use]
pub fn sensor_tags(
    (width, height): (u32, u32),
    (bits, compression): (u16, u16),
    pattern: [u8; 4],
) -> Vec<(u16, Value)> {
    vec![
        (254, Value::Longs(vec![0])),
        (256, Value::Longs(vec![width])),
        (257, Value::Longs(vec![height])),
        (258, Value::Shorts(vec![bits])),
        (259, Value::Shorts(vec![compression])),
        (262, Value::Shorts(vec![32803])),
        (33421, Value::Shorts(vec![2, 2])),
        (33422, Value::Bytes(pattern.to_vec())),
    ]
}

impl Dng {
    /// A sensor of 16-bit samples, stored as they are in one strip, with
    /// a filter of `pattern`, a camera that sees in sRGB's colours and a
    /// neutral white balance.
    #[must_use]
    pub fn bayer(width: u32, height: u32, pattern: [u8; 4], samples: &[u16]) -> Self {
        let mut raw = sensor_tags((width, height), (16, 1), pattern);
        raw.extend([(277, Value::Shorts(vec![1])), (278, Value::Longs(vec![height]))]);
        let strip = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self { big: false, main: srgb_camera(), raw, pieces: vec![strip], tiled: false }
    }

    /// The tag set, replacing any it had.
    #[must_use]
    pub fn with(mut self, tag: u16, value: Value, main: bool) -> Self {
        let tags = if main { &mut self.main } else { &mut self.raw };
        tags.retain(|(t, _)| *t != tag);
        tags.push((tag, value));
        self
    }

    /// The whole file.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut file = Tiff::new(self.big);
        let offsets = self.pieces.iter().map(|piece| file.blob(piece)).collect();
        let counts = self
            .pieces
            .iter()
            .map(|piece| u32::try_from(piece.len()).unwrap_or(u32::MAX))
            .collect();
        let (offset_tag, count_tag) = if self.tiled { (324, 325) } else { (273, 279) };
        let raw = unless_set(
            &self.raw,
            [(offset_tag, Value::Longs(offsets)), (count_tag, Value::Longs(counts))],
        );
        let raw_at = file.directory(&raw, 0);
        let main = unless_set(
            &self.main,
            [(50706, Value::Bytes(vec![1, 4, 0, 0])), (330, Value::Longs(vec![raw_at]))],
        );
        let main_at = file.directory(&main, 0);
        file.finished(main_at)
    }
}

/// The main directory's tags for a camera that sees in sRGB's colours,
/// measured in daylight, with a neutral white balance.
fn srgb_camera() -> Vec<(u16, Value)> {
    let matrix =
        SRGB_FROM_XYZ.as_flattened().iter().map(|&v| (round(v * 1e6), 1_000_000)).collect();
    vec![
        (50721, Value::SignedRationals(matrix)),
        (50778, Value::Shorts(vec![21])),
        (50728, Value::Rationals(vec![(1, 1); 3])),
    ]
}

/// The tags with these added, unless a test set them already.
fn unless_set(tags: &[(u16, Value)], more: [(u16, Value); 2]) -> Vec<(u16, Value)> {
    let mut tags = tags.to_vec();
    for (tag, value) in more {
        if !tags.iter().any(|(t, _)| *t == tag) {
            tags.push((tag, value));
        }
    }
    tags
}

fn round(v: f64) -> i32 {
    i32::saturating_from(v.round())
}

/// A raw file in a camera's own format being made: the main directory's
/// tags, the sensor directory's, the sensor data in one strip, the JPEG
/// the camera made, and the maker note's tags.
#[derive(Clone, Debug, Default)]
pub struct CameraFile {
    /// Whether the file is big-endian.
    pub big: bool,
    /// Canon's CR2: the mark after the header, the sensor in the fourth
    /// directory, and a maker note that is a directory of the file.
    /// Otherwise the sensor is a sub-directory and the maker note Nikon's,
    /// a TIFF of its own.
    pub canon: bool,
    /// The main directory's tags.
    pub main: Vec<(u16, Value)>,
    /// The sensor directory's tags.
    pub raw: Vec<(u16, Value)>,
    /// The sensor data, in one strip.
    pub data: Vec<u8>,
    /// The JPEG the camera made.
    pub jpeg: Vec<u8>,
    /// The maker note's tags.
    pub note: Vec<(u16, Value)>,
}

impl CameraFile {
    /// The whole file.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut file = if self.canon { Tiff::cr2() } else { Tiff::new(self.big) };
        let strip = file.blob(&self.data);
        let jpeg = file.blob(&self.jpeg);
        let raw = unless_set(
            &self.raw,
            [(273, Value::Longs(vec![strip])), (279, Value::Longs(vec![length(&self.data)]))],
        );
        let raw_at = file.directory(&raw, 0);
        let mut main = self.main.clone();
        if let Some(exif) = self.exif(&mut file) {
            main.push((34665, Value::Longs(vec![exif])));
        }
        let main_at = self.main_directory(&mut file, main, raw_at, jpeg);
        file.finished(main_at)
    }

    /// The Exif directory holding the maker note, when there is one.
    fn exif(&self, file: &mut Tiff) -> Option<u32> {
        if self.note.is_empty() {
            return None;
        }
        let note = if self.canon {
            file.directory_bytes(&self.note, 0)
        } else {
            nikon_note(self.big, &self.note)
        };
        Some(file.directory(&[(37500, Value::Undefined(note))], 0))
    }

    /// The main directory, pointing to the JPEG and the sensor's: the
    /// CR2's fourth in the chain, any other's a sub-directory.
    fn main_directory(
        &self,
        file: &mut Tiff,
        mut main: Vec<(u16, Value)>,
        raw_at: u32,
        jpeg: u32,
    ) -> u32 {
        if self.canon {
            main.extend([
                (273, Value::Longs(vec![jpeg])),
                (279, Value::Longs(vec![length(&self.jpeg)])),
            ]);
            let third = file.directory(&[(256, Value::Longs(vec![1]))], raw_at);
            let second = file.directory(&[(256, Value::Longs(vec![1]))], third);
            return file.directory(&main, second);
        }
        main.extend([
            (330, Value::Longs(vec![raw_at])),
            (513, Value::Longs(vec![jpeg])),
            (514, Value::Longs(vec![length(&self.jpeg)])),
        ]);
        file.directory(&main, 0)
    }
}

fn length(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap_or(u32::MAX)
}

/// Nikon's maker note: its name and version, then a TIFF of its own.
fn nikon_note(big: bool, tags: &[(u16, Value)]) -> Vec<u8> {
    let mut note = Tiff::new(big);
    let at = note.directory(tags, 0);
    let mut out = b"Nikon\0\x02\x10\0\0".to_vec();
    out.extend(note.finished(at));
    out
}
