//! AVIF keeps its packet as an item of the `meta` box: a `mime` item of
//! type `application/rdf+xml`, which a `cdsc` reference says describes the
//! picture, its bytes placed by `iloc`.
//!
//! The packet goes in an `mdat` box at the end; the `meta` box gains the
//! item, and every place in the file after the `meta` box moves by as much
//! as it grew.

mod boxes;

pub(super) use boxes::boxed;
use boxes::{Boxed, Extent, Iloc, Location, Reader, boxes, info_id, put_id, xmp_info};

/// What places the file's items: its `meta` box and the boxes in it.
struct File<'a> {
    bytes: &'a [u8],
    meta: Boxed,
    children: Vec<Boxed>,
    iloc: Iloc,
    /// The ids of the items described.
    infos: Vec<u32>,
    /// The picture's own item.
    primary: u32,
}

impl<'a> File<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let (meta, children) = opened(bytes)?;
        let find = |kind: &[u8; 4]| children.iter().copied().find(|b| &b.kind == kind);
        let iloc = Iloc::read(bytes, find(b"iloc")?)?;
        let infos = infos(bytes, find(b"iinf")?)?;
        let primary = primary(bytes, find(b"pitm")?)?;
        Some(Self { bytes, meta, children, iloc, infos, primary })
    }

    fn child(&self, kind: [u8; 4]) -> Option<Boxed> {
        self.children.iter().copied().find(|b| b.kind == kind)
    }

    /// The next free item id, which a two-byte id must hold.
    fn new_id(&self) -> Option<u32> {
        let ids = self.infos.iter().copied().chain(self.iloc.items.iter().map(|l| l.item));
        ids.max()?.checked_add(1).filter(|&id| u16::try_from(id).is_ok())
    }

    /// The `iinf` box with an info for the packet `id` added.
    fn infos_with(&self, id: u32) -> Option<Vec<u8>> {
        let iinf = self.child(*b"iinf")?;
        let wide = self.bytes.get(iinf.body)? != &0;
        let mut body = self.bytes.get(iinf.body..iinf.body + 4)?.to_vec();
        put_id(&mut body, wide, u32::try_from(self.infos.len() + 1).ok()?)?;
        body.extend_from_slice(self.bytes.get(infos_start(self.bytes, iinf)?..iinf.end)?);
        body.extend(xmp_info(id)?);
        boxed(*b"iinf", &body)
    }

    /// The `iref` box with the packet `id` said to describe the picture.
    fn references_with(&self, id: u32) -> Option<Vec<u8>> {
        let mut references = match self.child(*b"iref") {
            Some(iref) => self.bytes.get(iref.body..iref.end)?.to_vec(),
            None => vec![0; 4],
        };
        let wide = references.first() != Some(&0);
        let mut reference = Vec::new();
        put_id(&mut reference, wide, id)?;
        reference.extend_from_slice(&1_u16.to_be_bytes());
        put_id(&mut reference, wide, self.primary)?;
        references.extend(boxed(*b"cdsc", &reference)?);
        boxed(*b"iref", &references)
    }

    /// The `meta` box with these boxes in place of its own, and those it
    /// has none of at its end.
    fn meta_with(&self, new: &[([u8; 4], Vec<u8>)]) -> Option<Vec<u8>> {
        let find = |kind| new.iter().find(|(new, _)| *new == kind).map(|(_, bytes)| &bytes[..]);
        let mut body = self.bytes.get(self.meta.body..self.meta.body + 4)?.to_vec();
        for child in &self.children {
            let own = self.bytes.get(child.start..child.end)?;
            body.extend_from_slice(find(child.kind).unwrap_or(own));
        }
        for (_, added) in new.iter().filter(|(kind, _)| self.child(*kind).is_none()) {
            body.extend_from_slice(added);
        }
        boxed(*b"meta", &body)
    }

    /// The `meta` box with an item for a packet of this length that starts
    /// at `at`, everything after the box having moved on by `grown`.
    fn describing(&self, length: usize, (grown, at): (usize, usize)) -> Option<Vec<u8>> {
        let id = self.new_id()?;
        let iloc = self.places(grown, (id, at, length))?;
        let (iinf, iref) = (self.infos_with(id)?, self.references_with(id)?);
        self.meta_with(&[(*b"iloc", iloc), (*b"iinf", iinf), (*b"iref", iref)])
    }

    /// The places of every item, those after the `meta` box moved on by
    /// `grown`, and the packet `id` at `at`.
    fn places(&self, grown: usize, (id, at, length): (u32, usize, usize)) -> Option<Vec<u8>> {
        let mut iloc = self.iloc.clone();
        iloc.offset_size = iloc.offset_size.max(4);
        iloc.length_size = iloc.length_size.max(4);
        for location in iloc.items.iter_mut().filter(|l| (l.method, l.reference) == (0, 0)) {
            moved(location, self.meta, grown)?;
        }
        let (offset, length) = (u64::try_from(at).ok()?, u64::try_from(length).ok()?);
        let extents = vec![Extent { index: 0, offset, length }];
        iloc.items.push(Location { item: id, method: 0, reference: 0, base: 0, extents });
        iloc.write()
    }
}

/// The file's `meta` box, and the boxes in it.
fn opened(bytes: &[u8]) -> Option<(Boxed, Vec<Boxed>)> {
    let top = boxes(bytes, 0..bytes.len())?;
    let meta = top.into_iter().find(|b| &b.kind == b"meta")?;
    Some((meta, boxes(bytes, meta.body.checked_add(4)?..meta.end)?))
}

/// Where the infos in the `iinf` box start, after how many there are.
fn infos_start(bytes: &[u8], iinf: Boxed) -> Option<usize> {
    iinf.body.checked_add(if bytes.get(iinf.body)? == &0 { 6 } else { 8 })
}

/// The ids of the items the `iinf` box lists.
fn infos(bytes: &[u8], iinf: Boxed) -> Option<Vec<u32>> {
    let entries = boxes(bytes, infos_start(bytes, iinf)?..iinf.end)?;
    entries.into_iter().map(|info| info_id(bytes, info)).collect()
}

/// The primary item's id, from the `pitm` box.
fn primary(bytes: &[u8], pitm: Boxed) -> Option<u32> {
    let mut reader = Reader::body(bytes, pitm)?;
    let wide = reader.u8()? != 0;
    reader.array::<3>()?;
    reader.id(wide)
}

/// Moves an item's runs that lie after the `meta` box on by `grown`.
fn moved(location: &mut Location, meta: Boxed, grown: usize) -> Option<()> {
    let (end, grown) = (u64::try_from(meta.end).ok()?, u64::try_from(grown).ok()?);
    for extent in &mut location.extents {
        let at = location.base.checked_add(extent.offset)?;
        extent.offset = if at >= end { at.checked_add(grown)? } else { at };
    }
    location.base = 0;
    Some(())
}

/// The file with the packet in an item of its own.
pub(super) fn with(bytes: &[u8], packet: &str) -> Option<Vec<u8>> {
    let file = File::read(bytes)?;
    let described = file.describing(packet.len(), (0, 0))?;
    let grown = described.len().checked_sub(file.meta.end - file.meta.start)?;
    let meta = file.describing(packet.len(), (grown, bytes.len() + grown + 8))?;
    let (before, after) = (bytes.get(..file.meta.start)?, bytes.get(file.meta.end..)?);
    Some([before, &meta, after, &boxed(*b"mdat", packet.as_bytes())?].concat())
}

#[cfg(test)]
mod tests;
