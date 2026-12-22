//! HEIF files, HEIC and AVIF, keep their packet as an item of the `meta`
//! box: a `mime` item of type `application/rdf+xml`, which a `cdsc`
//! reference says describes the picture, its bytes placed by `iloc`. A
//! packet that describes another picture in the file, such as a phone's
//! HDR gain map, is left alone.
//!
//! A packet that fits where the old one was is written there, with the
//! room left over as spaces. Otherwise the old one is blanked and the new
//! one, with room to grow, goes in an `mdat` box at the end; the `meta` box
//! gains the item if it is new, and every place in the file after the
//! `meta` box moves by as much as it grew.

mod boxes;

use std::collections::BTreeMap;
use std::ops::Range;

use boxes::{Boxed, Extent, Iloc, Info, Location, Reader, boxed, boxes, put_id};

use super::{Make, ROOM, padded, unpadded};
use sin_cast::SaturatingFrom;

const XMP_TYPE: &[u8] = b"application/rdf+xml";
const UNREADABLE: &str = "it is not a HEIF file this app can read";
const LAYOUT: &str = "its layout is one this app does not rewrite";
const DIFFERED: &str = "the new file's picture differed";

/// Whether the bytes are a HEIF file: a HEIC, HEIF or AVIF photo.
pub(super) fn is_heif(bytes: &[u8]) -> bool {
    sin_imaging::heif::is_heif(bytes) || sin_avif::is_avif(bytes)
}

/// What places a HEIF file's items: its boxes, its `meta` box and the
/// boxes in it.
struct File {
    top: Vec<Boxed>,
    meta: Boxed,
    children: Vec<Boxed>,
    iloc: Iloc,
    infos: Vec<Info>,
    primary: u32,
    /// The items each `cdsc` reference says an item describes.
    described: BTreeMap<u32, Vec<u32>>,
}

impl File {
    fn read(bytes: &[u8]) -> Option<Self> {
        let top = boxes(bytes, 0..bytes.len())?;
        let (meta, children) = meta_and_children(bytes, &top)?;
        let find = |kind: &[u8; 4]| children.iter().copied().find(|b| &b.kind == kind);
        let iloc = Iloc::read(bytes, find(b"iloc")?)?;
        let infos = infos(bytes, find(b"iinf")?)?;
        let primary = primary(bytes, find(b"pitm")?)?;
        let described = find(b"iref").map_or_else(|| Some(BTreeMap::new()), |b| cdsc(bytes, b))?;
        Some(Self { top, meta, children, iloc, infos, primary, described })
    }

    fn child(&self, kind: [u8; 4]) -> Option<Boxed> {
        self.children.iter().copied().find(|b| b.kind == kind)
    }

    /// The place of the photo's XMP packet, if the file has one: the one
    /// that describes the primary picture, else one not said to describe
    /// any.
    fn xmp(&self) -> Option<&Location> {
        let packets = || self.infos.iter().filter(|info| info.xmp).map(|info| info.id);
        let describes = |id: &u32| self.described.get(id).map(|to| to.contains(&self.primary));
        let ours = packets().find(|id| describes(id) == Some(true));
        let id = ours.or_else(|| packets().find(|id| describes(id).is_none()))?;
        self.iloc.items.iter().find(|location| location.item == id)
    }

    /// An item's bytes, if they are in this file.
    fn data(&self, bytes: &[u8], location: &Location) -> Option<Vec<u8>> {
        let within = match (location.method, location.reference) {
            (0, 0) => 0..bytes.len(),
            (1, 0) => self.child(*b"idat").map(|idat| idat.body..idat.end)?,
            _ => return None,
        };
        let mut data = Vec::new();
        for extent in &location.extents {
            data.extend_from_slice(bytes.get(span(location.base, extent, &within)?)?);
        }
        Some(data)
    }
}

/// The one `meta` box at the top of the file and the boxes inside it.
fn meta_and_children(bytes: &[u8], top: &[Boxed]) -> Option<(Boxed, Vec<Boxed>)> {
    let mut metas = top.iter().copied().filter(|b| &b.kind == b"meta");
    let (meta, None) = (metas.next()?, metas.next()) else { return None };
    Some((meta, boxes(bytes, meta.body.checked_add(4)?..meta.end)?))
}

/// The item infos the `iinf` box lists.
fn infos(bytes: &[u8], iinf: Boxed) -> Option<Vec<Info>> {
    let skip = if bytes.get(iinf.body)? == &0 { 6 } else { 8 };
    let entries = boxes(bytes, iinf.body.checked_add(skip)?..iinf.end)?;
    let infos = entries.into_iter().filter(|b| &b.kind == b"infe");
    infos.map(|b| Info::read(bytes, b)).collect()
}

/// The primary item's id, from the `pitm` box.
fn primary(bytes: &[u8], pitm: Boxed) -> Option<u32> {
    let mut reader = Reader { bytes: bytes.get(..pitm.end)?, at: pitm.body };
    let wide = reader.u8()? != 0;
    reader.take(3)?;
    reader.id(wide)
}

/// The items each item describes, by the `cdsc` references in the `iref`
/// box.
fn cdsc(bytes: &[u8], iref: Boxed) -> Option<BTreeMap<u32, Vec<u32>>> {
    let wide = bytes.get(iref.body)? != &0;
    let mut described = BTreeMap::<u32, Vec<u32>>::new();
    let references = boxes(bytes, iref.body.checked_add(4)?..iref.end)?;
    for reference in references.into_iter().filter(|b| &b.kind == b"cdsc") {
        let (from, to) = Reader::body(bytes, reference)?.reference(wide)?;
        described.entry(from).or_default().extend(to);
    }
    Some(described)
}

/// Where an extent lies, from the location's base, inside `within`; to its
/// end when its length is nought.
fn span(base: u64, extent: &Extent, within: &Range<usize>) -> Option<Range<usize>> {
    let start = usize::try_from(base.checked_add(extent.offset)?).ok()?;
    let start = within.start.checked_add(start)?;
    let length = usize::try_from(extent.length).ok()?;
    let end = if length == 0 { within.end } else { start.checked_add(length)? };
    (end <= within.end).then_some(start..end)
}

/// The file with the packet `make` gives in its XMP item, or `None` if it
/// already says the same.
pub(super) fn rewrite(bytes: &[u8], make: Make<'_>) -> Result<Option<Vec<u8>>, String> {
    let file = File::read(bytes).ok_or(UNREADABLE)?;
    let old = file.xmp();
    let existing = existing(bytes, &file)?;
    let packet = make(existing.as_deref());
    if existing.as_deref() == Some(unpadded(&packet).as_str()) {
        return Ok(None);
    }
    let before = old.and_then(in_place);
    let (out, now) = match before.clone() {
        Some(place) if packet.len() <= place.len() => {
            let mut out = bytes.to_vec();
            let room = place.len() - packet.len();
            out.get_mut(place.clone()).ok_or(UNREADABLE)?.copy_from_slice(&padded(&packet, room));
            (out, Some(place))
        }
        _ => moved(bytes, &file, old, &packet).ok_or(LAYOUT)?,
    };
    let old_packet = before.zip(now).map(|(before, now)| Moved { before, now });
    check(bytes, &out, &file, (&packet, old_packet)).ok_or(DIFFERED)?;
    Ok(Some(out))
}

/// What the file's packet says, without the room left in it.
fn existing(bytes: &[u8], file: &File) -> Result<Option<String>, String> {
    let old = file.xmp().map(|location| file.data(bytes, location).ok_or(LAYOUT)).transpose()?;
    let text = old.map(String::from_utf8).transpose();
    Ok(text.map_err(|_| "its details are not text")?.map(|text| unpadded(&text)))
}

/// Where the old packet was, and where its bytes are in the new file:
/// rewritten in place, or blanked.
struct Moved {
    before: Range<usize>,
    now: Range<usize>,
}

/// Where a packet lies in the file, if in one run that can be rewritten.
fn in_place(location: &Location) -> Option<Range<usize>> {
    let ([extent], 0, 0) = (&location.extents[..], location.method, location.reference) else {
        return None;
    };
    let start = usize::try_from(location.base.checked_add(extent.offset)?).ok()?;
    let length = usize::try_from(extent.length).ok().filter(|&length| length > 0)?;
    Some(start..start.checked_add(length)?)
}

/// The file with the packet in a new `mdat` box at its end, and where the
/// old packet, blanked, now is.
fn moved(
    bytes: &[u8],
    file: &File,
    old: Option<&Location>,
    packet: &str,
) -> Option<(Vec<u8>, Option<Range<usize>>)> {
    if !movable(file, old) {
        return None;
    }
    let data = padded(packet, ROOM);
    let (meta, delta) = grown(bytes, file, old, &data)?;
    let mut out = [bytes.get(..file.meta.start)?, &meta, bytes.get(file.meta.end..)?].concat();
    let blanked = match old.and_then(in_place) {
        Some(place) => Some(blank(&mut out, place, (file.meta, delta))?),
        None => None,
    };
    out.extend(boxed(*b"mdat", &data)?);
    Some((out, blanked))
}

/// Whether the file holds only boxes this writer moves safely, and the
/// packet already written, if any, lies in one piece.
fn movable(file: &File, old: Option<&Location>) -> bool {
    let simple = |b: &Boxed| matches!(&b.kind, b"ftyp" | b"meta" | b"mdat" | b"free" | b"skip");
    file.top.iter().all(simple) && old.is_none_or(|old| in_place(old).is_some())
}

/// Blanks the old packet where it now lies, once the `meta` box before it
/// grew by `delta`.
fn blank(
    out: &mut [u8],
    place: Range<usize>,
    (meta, delta): (Boxed, isize),
) -> Option<Range<usize>> {
    let start = moved_to(place.start, meta, delta)?;
    let now = start..start.checked_add(place.len())?;
    out.get_mut(now.clone())?.fill(b' ');
    Some(now)
}

/// The new `meta` box, with the packet's item placed at the end of the
/// file, and how much it grew.
fn grown(
    bytes: &[u8],
    file: &File,
    old: Option<&Location>,
    data: &[u8],
) -> Option<(Vec<u8>, isize)> {
    let id = old.map_or_else(|| new_id(file), |old| Some(old.item))?;
    let (iinf, iref) = match old {
        Some(_) => (None, None),
        None => added(bytes, file, id).map(|(iinf, iref)| (Some(iinf), Some(iref)))?,
    };
    let grown = Grown { id, data, iinf: iinf.as_deref(), iref: iref.as_deref() };
    let size = isize::try_from(grown.meta(bytes, file, 0, 0)?.len()).ok()?;
    let delta = size - isize::try_from(file.meta.end - file.meta.start).ok()?;
    let at = bytes.len().checked_add_signed(delta)?.checked_add(8)?;
    Some((grown.meta(bytes, file, delta, at)?, delta))
}

/// The next free item id, which a two-byte id must hold.
fn new_id(file: &File) -> Option<u32> {
    let ids = file.infos.iter().map(|info| info.id);
    let ids = ids.chain(file.iloc.items.iter().map(|l| l.item)).chain([file.primary]);
    ids.max()?.checked_add(1).filter(|&id| u16::try_from(id).is_ok())
}

/// The `iinf` box with an `infe` box for the packet added, and the `iref`
/// box with a reference from it to the picture.
fn added(bytes: &[u8], file: &File, id: u32) -> Option<(Vec<u8>, Vec<u8>)> {
    Some((infos_with(bytes, file, id)?, references_with(bytes, file, id)?))
}

/// The `iinf` box with an info for the packet `id` added.
fn infos_with(bytes: &[u8], file: &File, id: u32) -> Option<Vec<u8>> {
    let iinf = file.child(*b"iinf")?;
    let version = *bytes.get(iinf.body)?;
    let mut body = bytes.get(iinf.body..iinf.body + 4)?.to_vec();
    put_id(&mut body, version != 0, u32::try_from(file.infos.len() + 1).ok()?)?;
    let skip = if version == 0 { 6 } else { 8 };
    body.extend_from_slice(bytes.get(iinf.body + skip..iinf.end)?);
    body.extend(Info::xmp(id)?);
    boxed(*b"iinf", &body)
}

/// The `iref` box with the packet `id` said to describe the primary item.
fn references_with(bytes: &[u8], file: &File, id: u32) -> Option<Vec<u8>> {
    let mut references = match file.child(*b"iref") {
        Some(iref) => bytes.get(iref.body..iref.end)?.to_vec(),
        None => vec![0; 4],
    };
    let wide = references.first() != Some(&0);
    let mut reference = Vec::new();
    put_id(&mut reference, wide, id)?;
    reference.extend_from_slice(&1_u16.to_be_bytes());
    put_id(&mut reference, wide, file.primary)?;
    references.extend(boxed(*b"cdsc", &reference)?);
    boxed(*b"iref", &references)
}

/// Where a place in the file goes once the `meta` box grows by `delta`:
/// places after it move, places before it stay, and places in it are not
/// expected.
fn moved_to(at: usize, meta: Boxed, delta: isize) -> Option<usize> {
    if at >= meta.end { at.checked_add_signed(delta) } else { (at < meta.start).then_some(at) }
}

/// What the `meta` box gains: the packet's item, its bytes, and the new
/// `iinf` and `iref` boxes if the item is new.
struct Grown<'a> {
    id: u32,
    data: &'a [u8],
    iinf: Option<&'a [u8]>,
    iref: Option<&'a [u8]>,
}

impl Grown<'_> {
    /// The new `meta` box, its places moved by `delta` and the packet at
    /// `at`.
    fn meta(&self, bytes: &[u8], file: &File, delta: isize, at: usize) -> Option<Vec<u8>> {
        let iloc = self.iloc(file, delta, at)?.write()?;
        let mut body = bytes.get(file.meta.body..file.meta.body + 4)?.to_vec();
        for child in &file.children {
            match &child.kind {
                b"iloc" => body.extend_from_slice(&iloc),
                b"iinf" => {
                    body.extend_from_slice(self.iinf.unwrap_or_else(|| child.whole(bytes)));
                    let new_iref = self.iref.filter(|_| file.child(*b"iref").is_none());
                    body.extend_from_slice(new_iref.unwrap_or_default());
                }
                b"iref" => body.extend_from_slice(self.iref.unwrap_or_else(|| child.whole(bytes))),
                _ => body.extend_from_slice(child.whole(bytes)),
            }
        }
        boxed(*b"meta", &body)
    }

    /// The places of every item, those in the file after the `meta` box
    /// moved by `delta`, and the packet's at `at`.
    fn iloc(&self, file: &File, delta: isize, at: usize) -> Option<Iloc> {
        let mut iloc = file.iloc.clone();
        iloc.offset_size = iloc.offset_size.max(4);
        iloc.length_size = iloc.length_size.max(4);
        let packet = self.location(at)?;
        for location in &mut iloc.items {
            if location.item == self.id {
                *location = packet.clone();
            } else if (location.method, location.reference) == (0, 0) {
                moved_location(location, file.meta, delta)?;
            }
        }
        if !iloc.items.iter().any(|location| location.item == self.id) {
            iloc.items.push(packet);
        }
        (iloc.version >= 2 || u16::try_from(iloc.items.len()).is_ok()).then_some(iloc)
    }

    /// The packet's place, written at `at`, as one run.
    fn location(&self, at: usize) -> Option<Location> {
        let extent = Extent {
            index: 0,
            offset: u64::try_from(at).ok()?,
            length: u64::saturating_from(self.data.len()),
        };
        Some(Location { item: self.id, method: 0, reference: 0, base: 0, extents: vec![extent] })
    }
}

/// An item's runs as places in the file, moved as the `meta` box grows.
/// A run to the end of the file would take in the packet, so is refused.
fn moved_location(location: &mut Location, meta: Boxed, delta: isize) -> Option<()> {
    for extent in &mut location.extents {
        let at = usize::try_from(location.base.checked_add(extent.offset)?).ok()?;
        extent.offset = u64::try_from(moved_to(at, meta, delta)?).ok()?;
        (extent.length > 0).then_some(())?;
    }
    location.base = 0;
    Some(())
}

/// Whether the new file holds every item but the packet with the same
/// bytes, every other box the same, and the packet.
fn check(
    bytes: &[u8],
    out: &[u8],
    file: &File,
    (packet, old): (&str, Option<Moved>),
) -> Option<()> {
    let new = File::read(out)?;
    let (written, text) = own_packet(out, &new)?;
    (unpadded(&text) == unpadded(packet) && new.primary == file.primary).then_some(())?;
    same_items(bytes, out, (file, &new), written)?;
    let Some(moved) = old else { return same_boxes(bytes, out, file, &new) };
    same_but_blanked(bytes, out, (file, &new), moved)
}

/// The id and text of the photo's own XMP packet in the written file.
fn own_packet(out: &[u8], new: &File) -> Option<(u32, String)> {
    let written = new.xmp()?;
    Some((written.item, String::from_utf8(new.data(out, written)?).ok()?))
}

/// Whether the old packet is blanked or rewritten where it was, and the
/// boxes are otherwise the same.
fn same_but_blanked(
    bytes: &[u8],
    out: &[u8],
    (file, new): (&File, &File),
    Moved { before, now }: Moved,
) -> Option<()> {
    let blanked = out.get(now.clone())?.iter().all(|&byte| byte == b' ');
    let rewritten = new.xmp().and_then(in_place) == Some(now.clone());
    (blanked || rewritten).then_some(())?;
    let mut restored = out.to_vec();
    restored.get_mut(now)?.copy_from_slice(bytes.get(before)?);
    same_boxes(bytes, &restored, file, new)
}

/// Whether every item but the packet holds the same bytes, or is placed
/// the same way when its bytes are not in the file, and is described the
/// same way.
fn same_items(bytes: &[u8], out: &[u8], (file, new): (&File, &File), packet: u32) -> Option<()> {
    for old in file.iloc.items.iter().filter(|l| l.item != packet) {
        let now = new.iloc.items.iter().find(|l| l.item == old.item)?;
        let same = match (file.data(bytes, old), new.data(out, now)) {
            (Some(before), Some(after)) => before == after,
            _ => old == now,
        };
        same.then_some(())?;
    }
    let infos = |f: &File, b: &[u8]| -> Vec<Vec<u8>> {
        f.infos.iter().filter(|i| i.id != packet).map(|i| i.boxed.whole(b).to_vec()).collect()
    };
    (infos(file, bytes) == infos(new, out)).then_some(())
}

/// Whether the boxes outside `meta`, and those in it that do not place or
/// describe items, are the same, and the old references are kept.
fn same_boxes(bytes: &[u8], out: &[u8], file: &File, new: &File) -> Option<()> {
    let others = |boxes: &[Boxed], b: &[u8], skip: &[&[u8; 4]]| -> Vec<Vec<u8>> {
        let kept = boxes.iter().filter(|x| !skip.contains(&&x.kind));
        kept.map(|x| x.whole(b).to_vec()).collect()
    };
    let top = others(&file.top, bytes, &[b"meta"]);
    let new_top = others(&new.top, out, &[b"meta"]);
    let grown = new_top.len() == top.len() + 1
        && new_top.last().is_some_and(|b| b.get(4..8) == Some(b"mdat"));
    (new_top.get(..top.len()) == Some(top.as_slice()) && (new_top.len() == top.len() || grown))
        .then_some(())?;
    let skip: [&[u8; 4]; 3] = [b"iloc", b"iinf", b"iref"];
    (others(&file.children, bytes, &skip) == others(&new.children, out, &skip)).then_some(())?;
    let references = |f: &File, b: &[u8]| {
        f.child(*b"iref").map(|r| b.get(r.body..r.end).unwrap_or_default().to_vec())
    };
    let kept = references(file, bytes)
        .is_none_or(|old| references(new, out).is_some_and(|now| now.starts_with(&old)));
    kept.then_some(())
}

#[cfg(test)]
mod tests;
