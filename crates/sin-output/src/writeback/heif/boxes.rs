//! Reading and writing the boxes of a HEIF file that place its items.

use std::ops::Range;

/// A box: its kind, where it starts, where what it holds starts, and where
/// it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Boxed {
    pub(super) kind: [u8; 4],
    pub(super) start: usize,
    pub(super) body: usize,
    pub(super) end: usize,
}

impl Boxed {
    pub(super) fn whole(self, bytes: &[u8]) -> &[u8] {
        bytes.get(self.start..self.end).unwrap_or_default()
    }
}

/// The boxes one after another in `range`. A box running to the end of
/// the file, with no size, is not read.
pub(super) fn boxes(bytes: &[u8], range: Range<usize>) -> Option<Vec<Boxed>> {
    let mut found = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let boxed = box_at(bytes, at).filter(|boxed| boxed.end <= range.end)?;
        at = boxed.end;
        found.push(boxed);
    }
    Some(found)
}

/// The box that starts at `at`, if its size holds its header.
fn box_at(bytes: &[u8], at: usize) -> Option<Boxed> {
    let mut header = Reader { bytes, at };
    let (size, kind) = (header.u32()?, header.array::<4>()?);
    let size = match size {
        0 => return None,
        1 => usize::try_from(header.u64()?).ok()?,
        size => usize::try_from(size).ok()?,
    };
    let body = header.at + if &kind == b"uuid" { 16 } else { 0 };
    let end = at.checked_add(size)?;
    (body <= end).then_some(Boxed { kind, start: at, body, end })
}

/// A box of `kind` holding `body`.
pub(super) fn boxed(kind: [u8; 4], body: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(body.len().checked_add(8)?).ok()?;
    Some([&size.to_be_bytes()[..], &kind, body].concat())
}

/// Reads numbers and strings, big end first, one after another.
pub(super) struct Reader<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Reader<'a> {
    /// A reader of a box's body that stops where the box ends.
    pub(super) fn body(bytes: &'a [u8], boxed: Boxed) -> Option<Self> {
        Some(Self { bytes: bytes.get(..boxed.end)?, at: boxed.body })
    }
}

impl Reader<'_> {
    pub(super) fn take(&mut self, length: usize) -> Option<&[u8]> {
        let taken = self.bytes.get(self.at..self.at.checked_add(length)?)?;
        self.at += length;
        Some(taken)
    }

    pub(super) fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    /// The item a reference is from, and those it is to.
    pub(super) fn reference(&mut self, wide: bool) -> Option<(u32, Vec<u32>)> {
        let (from, count) = (self.id(wide)?, self.u16()?);
        let to = (0..count).map(|_| self.id(wide)).collect::<Option<_>>()?;
        Some((from, to))
    }

    pub(super) fn u8(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }

    pub(super) fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_be_bytes)
    }

    pub(super) fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }

    pub(super) fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_be_bytes)
    }

    /// A number of `size` bytes: none, four or eight.
    pub(super) fn sized(&mut self, size: u8) -> Option<u64> {
        match size {
            0 => Some(0),
            4 => self.u32().map(u64::from),
            8 => self.u64(),
            _ => None,
        }
    }

    /// An item id: two bytes in the first versions of a box, else four.
    pub(super) fn id(&mut self, wide: bool) -> Option<u32> {
        if wide { self.u32() } else { self.u16().map(u32::from) }
    }

    /// A string ended by a zero byte, or by the end of the box.
    pub(super) fn text(&mut self) -> &[u8] {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let length = rest.iter().position(|&byte| byte == 0).unwrap_or(rest.len());
        self.at += (length + 1).min(rest.len());
        rest.get(..length).unwrap_or_default()
    }
}

/// Writes `value` in `size` bytes: none (only for nought), four or eight.
pub(super) fn put_sized(out: &mut Vec<u8>, size: u8, value: u64) -> Option<()> {
    match size {
        0 => (value == 0).then_some(())?,
        4 => out.extend_from_slice(&u32::try_from(value).ok()?.to_be_bytes()),
        8 => out.extend_from_slice(&value.to_be_bytes()),
        _ => return None,
    }
    Some(())
}

/// Writes an item id in two bytes or four.
pub(super) fn put_id(out: &mut Vec<u8>, wide: bool, id: u32) -> Option<()> {
    if wide {
        out.extend_from_slice(&id.to_be_bytes());
    } else {
        out.extend_from_slice(&u16::try_from(id).ok()?.to_be_bytes());
    }
    Some(())
}

/// Where one item's bytes are, as the `iloc` box says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Location {
    pub(super) item: u32,
    /// 0 for places in the file, 1 for places in the `idat` box.
    pub(super) method: u8,
    /// 0 for this file.
    pub(super) reference: u16,
    pub(super) base: u64,
    pub(super) extents: Vec<Extent>,
}

/// One run of an item's bytes; a length of nought runs to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Extent {
    pub(super) index: u64,
    pub(super) offset: u64,
    pub(super) length: u64,
}

/// The `iloc` box: how wide its numbers are, and every item's place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Iloc {
    pub(super) version: u8,
    pub(super) flags: [u8; 3],
    pub(super) offset_size: u8,
    pub(super) length_size: u8,
    pub(super) base_size: u8,
    pub(super) index_size: u8,
    pub(super) items: Vec<Location>,
}

impl Iloc {
    pub(super) fn read(bytes: &[u8], boxed: Boxed) -> Option<Self> {
        let mut reader = Reader::body(bytes, boxed)?;
        let (version, flags) = (reader.u8()?, reader.array()?);
        let (sizes, more) = (reader.u8()?, reader.u8()?);
        let index_size = if version >= 1 { more & 15 } else { 0 };
        let mut iloc = Self {
            version,
            flags,
            offset_size: sizes >> 4,
            length_size: sizes & 15,
            base_size: more >> 4,
            index_size,
            items: Vec::new(),
        };
        let count = reader.id(version >= 2)?;
        for _ in 0..count {
            let location = iloc.location(&mut reader)?;
            iloc.items.push(location);
        }
        Some(iloc)
    }

    fn location(&self, reader: &mut Reader<'_>) -> Option<Location> {
        let item = reader.id(self.version >= 2)?;
        let method = if self.version >= 1 { reader.u16()? & 15 } else { 0 };
        let (reference, base) = (reader.u16()?, reader.sized(self.base_size)?);
        let count = reader.u16()?;
        let extents = (0..count).map(|_| self.extent(reader)).collect::<Option<Vec<_>>>()?;
        Some(Location { item, method: u8::try_from(method).ok()?, reference, base, extents })
    }

    /// One extent of an item's place.
    fn extent(&self, reader: &mut Reader<'_>) -> Option<Extent> {
        let index = if self.version >= 1 { reader.sized(self.index_size)? } else { 0 };
        let (offset, length) = (reader.sized(self.offset_size)?, reader.sized(self.length_size)?);
        Some(Extent { index, offset, length })
    }

    pub(super) fn write(&self) -> Option<Vec<u8>> {
        let mut body = vec![self.version];
        body.extend_from_slice(&self.flags);
        body.push(self.offset_size << 4 | self.length_size);
        body.push(self.base_size << 4 | self.index_size);
        put_id(&mut body, self.version >= 2, u32::try_from(self.items.len()).ok()?)?;
        for location in &self.items {
            self.put_location(&mut body, location)?;
        }
        boxed(*b"iloc", &body)
    }

    fn put_location(&self, body: &mut Vec<u8>, location: &Location) -> Option<()> {
        put_id(body, self.version >= 2, location.item)?;
        if self.version >= 1 {
            body.extend_from_slice(&u16::from(location.method).to_be_bytes());
        }
        body.extend_from_slice(&location.reference.to_be_bytes());
        put_sized(body, self.base_size, location.base)?;
        body.extend_from_slice(&u16::try_from(location.extents.len()).ok()?.to_be_bytes());
        for extent in &location.extents {
            if self.version >= 1 {
                put_sized(body, self.index_size, extent.index)?;
            }
            put_sized(body, self.offset_size, extent.offset)?;
            put_sized(body, self.length_size, extent.length)?;
        }
        Some(())
    }
}

/// One item as the `iinf` box describes it, and where its `infe` box is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Info {
    pub(super) id: u32,
    /// Whether it is an XMP packet.
    pub(super) xmp: bool,
    pub(super) boxed: Boxed,
}

impl Info {
    pub(super) fn read(bytes: &[u8], boxed: Boxed) -> Option<Self> {
        let mut reader = Reader::body(bytes, boxed)?;
        let version = reader.u8()?;
        reader.take(3)?;
        let id = reader.id(version >= 3)?;
        reader.u16()?;
        let kind = if version >= 2 { reader.array::<4>()? } else { *b"mime" };
        reader.text();
        let xmp = &kind == b"mime" && reader.text() == super::XMP_TYPE;
        Some(Self { id, xmp, boxed })
    }

    /// A new `infe` box for an XMP packet with this id.
    pub(super) fn xmp(id: u32) -> Option<Vec<u8>> {
        let mut body = vec![2, 0, 0, 0];
        put_id(&mut body, false, id)?;
        body.extend_from_slice(&[0, 0]);
        body.extend_from_slice(b"mime\0");
        body.extend_from_slice(super::XMP_TYPE);
        body.push(0);
        boxed(*b"infe", &body)
    }
}
