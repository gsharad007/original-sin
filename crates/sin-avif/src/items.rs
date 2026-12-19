//! The items of an AVIF file's `meta` box: what kind each is, where its
//! bytes are, how items refer to one another and which properties each
//! has. A picture may be one AV1 item, a grid of them, or a gain map's
//! tone-mapped picture made from a base picture; its alpha is another such
//! item that refers to it.
//!
//! Nothing here sets memory aside by a count the file gives: boxes are
//! walked as they come, and an item's bytes are only copied once every
//! piece has been found inside the file, with all the pieces of all the
//! items adding up to no more than a few times the file.

use crate::boxes::{Found, Properties, boxes, child, index_of, long, word};
use sin_cast::SaturatingFrom;

/// The most pieces a file's items may be stored in, all told: a picture is
/// stored in one or a few, and a file holds a few items, or a few hundred
/// tiles of a grid.
const MOST_PIECES: u64 = 4096;
/// How many times its own length the pieces of a file may add up to: items
/// may share bytes, and a piece may run to the end of the file.
const MOST_COPIES: u64 = 4;

/// The items of a file.
#[derive(Debug, Default)]
pub(super) struct Items<'a> {
    file: &'a [u8],
    /// The item the file shows.
    pub primary: u32,
    kinds: Vec<(u32, [u8; 4])>,
    places: Vec<Place>,
    /// The bytes of the `idat` box, which items may be stored in.
    idat: &'a [u8],
    links: Vec<Link>,
    shared: Vec<Found<'a>>,
    associations: Vec<(u32, Vec<u16>)>,
}

/// Where an item's bytes are: pieces of the file or of `idat`, each from
/// where it starts, and how long it is unless it runs to the end.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Place {
    id: u32,
    in_idat: bool,
    pieces: Vec<(u64, Option<u64>)>,
}

/// One item referring to others, as `iref` gives it.
#[derive(Debug, PartialEq, Eq)]
struct Link {
    kind: [u8; 4],
    from: u32,
    to: Vec<u32>,
}

impl<'a> Items<'a> {
    /// The items of `file`, or `None` without a `meta` box naming the
    /// primary item, or when its items are stored in too many pieces or
    /// would be copied too many times over.
    pub(super) fn read(file: &'a [u8]) -> Option<Self> {
        let meta = child(file, *b"meta")?.get(4..)?;
        let primary = primary_item(child(meta, *b"pitm")?)?;
        let places = match child(meta, *b"iloc") {
            Some(iloc) => places(iloc, u64::saturating_from(file.len()))?,
            None => Vec::new(),
        };
        let (shared, associations) = child(meta, *b"iprp").map(shared).unwrap_or_default();
        Some(Self {
            file,
            primary,
            kinds: child(meta, *b"iinf").map(kinds).unwrap_or_default(),
            places,
            idat: child(meta, *b"idat").unwrap_or_default(),
            links: child(meta, *b"iref").map(links).unwrap_or_default(),
            shared,
            associations,
        })
    }

    /// The item's kind, such as `av01`, `grid` or `tmap`.
    pub(super) fn kind(&self, id: u32) -> Option<[u8; 4]> {
        self.kinds.iter().find(|(item, _)| *item == id).map(|&(_, kind)| kind)
    }

    /// The item's bytes, its pieces put together, or `None` when one lies
    /// outside the file or the item is stored in a way not read here.
    pub(super) fn data(&self, id: u32) -> Option<Vec<u8>> {
        let place = self.places.iter().find(|place| place.id == id)?;
        let source = if place.in_idat { self.idat } else { self.file };
        let mut data = Vec::new();
        for &(from, length) in &place.pieces {
            let from = usize::try_from(from).ok()?;
            let piece = match length {
                None => source.get(from..)?,
                Some(length) => {
                    source.get(from..from.checked_add(usize::try_from(length).ok()?)?)?
                }
            };
            data.extend_from_slice(piece);
        }
        Some(data)
    }

    /// The items `from` refers to by a link of `kind`, in order.
    pub(super) fn linked(&self, kind: [u8; 4], from: u32) -> &[u32] {
        let found = self.links.iter().find(|link| link.kind == kind && link.from == from);
        found.map_or(&[], |link| &link.to)
    }

    /// The items that refer to `to` by a link of `kind`.
    pub(super) fn linking(&self, kind: [u8; 4], to: u32) -> impl Iterator<Item = u32> + '_ {
        let links =
            self.links.iter().filter(move |link| link.kind == kind && link.to.contains(&to));
        links.map(|link| link.from).filter(move |&from| from != to)
    }

    /// What the item's properties say.
    pub(super) fn properties(&self, id: u32) -> Properties {
        let mut properties = Properties::default();
        let indices = self.associations.iter().find(|(item, _)| *item == id);
        for &index in indices.map_or(&[][..], |(_, indices)| indices) {
            if let Some(&found) =
                usize::from(index).checked_sub(1).and_then(|at| self.shared.get(at))
            {
                properties.take(found);
            }
        }
        properties
    }
}

/// The primary item's id, from the `pitm` box.
fn primary_item(pitm: &[u8]) -> Option<u32> {
    if *pitm.first()? == 0 { word(pitm, 4).map(u32::from) } else { long(pitm, 4) }
}

/// Each item's id and kind, from the `infe` boxes in `iinf`. Entries of
/// versions before 2 name no kind and are left out.
fn kinds(iinf: &[u8]) -> Vec<(u32, [u8; 4])> {
    let start = if iinf.first() == Some(&0) { 6 } else { 8 };
    let entries = boxes(iinf.get(start..).unwrap_or_default());
    entries.filter(|(kind, _)| kind == b"infe").filter_map(|(_, infe)| kind_of(infe)).collect()
}

fn kind_of(infe: &[u8]) -> Option<(u32, [u8; 4])> {
    let (id, at) = match *infe.first()? {
        2 => (u32::from(word(infe, 4)?), 6),
        3 => (long(infe, 4)?, 8),
        _ => return None,
    };
    // WHY: a protected item cannot be read without what protects it
    (word(infe, at)? == 0).then_some(())?;
    Some((id, infe.get(at + 2..at + 6)?.try_into().ok()?))
}

/// The links of `iref`: each child box is one item referring to others by
/// the box's kind.
fn links(iref: &[u8]) -> Vec<Link> {
    let wide = iref.first().is_some_and(|&version| version != 0);
    let id = |bytes: &[u8], at| if wide { long(bytes, at) } else { word(bytes, at).map(u32::from) };
    let size = if wide { 4 } else { 2 };
    let read = |(kind, body): Found<'_>| {
        let from = id(body, 0)?;
        let count = usize::from(word(body, size)?);
        let to = (0..count).map(|at| id(body, size + 2 + at * size)).collect::<Option<_>>()?;
        Some(Link { kind, from, to })
    };
    boxes(iref.get(4..).unwrap_or_default()).filter_map(read).collect()
}

/// The properties `ipco` holds, and which items have which, from `ipma`.
fn shared(iprp: &[u8]) -> (Vec<Found<'_>>, Vec<(u32, Vec<u16>)>) {
    let ipco = child(iprp, *b"ipco").map(|ipco| boxes(ipco).collect()).unwrap_or_default();
    (ipco, child(iprp, *b"ipma").and_then(associations).unwrap_or_default())
}

/// Each item's properties, as indices counted from one, from `ipma`.
fn associations(ipma: &[u8]) -> Option<Vec<(u32, Vec<u16>)>> {
    let short_ids = *ipma.first()? == 0;
    let wide = ipma.get(3)? & 1 == 1;
    let mut at = 8;
    let mut all = Vec::new();
    for _ in 0..long(ipma, 4)? {
        let (item, next) = association(ipma, at, (short_ids, wide))?;
        all.push(item);
        at = next;
    }
    Some(all)
}

/// One item's property indices, read at `at`, and where the next item
/// starts.
fn association(
    ipma: &[u8],
    at: usize,
    (short_ids, wide): (bool, bool),
) -> Option<((u32, Vec<u16>), usize)> {
    let item = if short_ids { word(ipma, at).map(u32::from) } else { long(ipma, at) }?;
    let at = at + if short_ids { 2 } else { 4 };
    let size = if wide { 2 } else { 1 };
    let count = usize::from(*ipma.get(at)?);
    let indices = ipma.get(at + 1..at + 1 + count * size)?;
    let indices = indices.chunks_exact(size).map(|index| index_of(index, wide)).collect();
    Some(((item, indices), at + 1 + count * size))
}

/// Where each item's pieces are, from `iloc`, in a file of `length`
/// bytes; `None` when the box is cut short, counts more items than it has
/// room for, or places too many pieces or bytes.
pub(super) fn places(iloc: &[u8], length: u64) -> Option<Vec<Place>> {
    let mut at = Numbers(iloc);
    let widths = Widths::read(&mut at)?;
    let items = at.take(widths.id)?;
    (items * widths.item() <= u64::saturating_from(at.0.len())).then_some(())?;
    let mut tally = Tally { pieces: 0, bytes: 0, length };
    let mut places = Vec::new();
    for _ in 0..items {
        let (place, read) = widths.place(&mut at, &mut tally)?;
        places.extend(read.then_some(place));
    }
    Some(places)
}

/// How many pieces and bytes the items placed so far take, in a file of
/// `length` bytes.
struct Tally {
    pieces: u64,
    bytes: u64,
    length: u64,
}

impl Tally {
    /// Counts a piece from `from`, `run` bytes long or to the end of the
    /// file when `run` is nought; `None` once all add up to too much.
    fn add(&mut self, from: u64, run: u64) -> Option<()> {
        let bytes = if run == 0 { self.length.saturating_sub(from) } else { run };
        self.bytes = self.bytes.saturating_add(bytes);
        (self.bytes <= self.length.saturating_mul(MOST_COPIES)).then_some(())
    }
}

/// The widths in bytes of the numbers an `iloc` box gives for each item.
struct Widths {
    /// The item's id, and the count of items.
    id: u64,
    /// How the item is stored, in versions 1 and 2.
    method: u64,
    /// Where the item's pieces are counted from.
    base: u64,
    /// A piece's index, in versions 1 and 2.
    index: u64,
    /// Where a piece starts.
    offset: u64,
    /// How long a piece is: none means it runs to the end.
    length: u64,
}

impl Widths {
    fn read(at: &mut Numbers<'_>) -> Option<Self> {
        let version = at.take(1)?;
        at.take(3)?;
        let (sizes, more) = (at.take(1)?, at.take(1)?);
        Some(Self {
            id: if version == 2 { 4 } else { 2 },
            method: if version == 0 { 0 } else { 2 },
            base: more >> 4,
            index: if version == 0 { 0 } else { more & 15 },
            offset: sizes >> 4,
            length: sizes & 15,
        })
    }

    /// The next item's place, and whether it is read here: pieces in other
    /// files, or counted from other items, are not.
    fn place(&self, at: &mut Numbers<'_>, tally: &mut Tally) -> Option<(Place, bool)> {
        let id = u32::try_from(at.take(self.id)?).ok()?;
        let method = at.take(self.method)? & 15;
        let reference = at.take(2)?;
        let base = at.take(self.base)?;
        let count = at.take(2)?;
        tally.pieces += count;
        (tally.pieces <= MOST_PIECES).then_some(())?;
        let piece = |_| self.piece(at, (base, tally));
        let pieces = (0..count).map(piece).collect::<Option<Vec<_>>>()?;
        Some((Place { id, in_idat: method == 1, pieces }, reference == 0 && method < 2))
    }

    /// One piece of an item's place, from `base`, counted in the tally.
    fn piece(
        &self,
        at: &mut Numbers<'_>,
        (base, tally): (u64, &mut Tally),
    ) -> Option<(u64, Option<u64>)> {
        at.take(self.index)?;
        let from = base.saturating_add(at.take(self.offset)?);
        let run = at.take(self.length)?;
        tally.add(from, run)?;
        Some((from, (run != 0).then_some(run)))
    }

    /// The fewest bytes an item can take: its id, how it is stored, its
    /// data reference, its base and its count of pieces.
    const fn item(&self) -> u64 {
        self.id + self.method + 2 + self.base + 2
    }
}

/// Big-endian numbers read one after another.
pub(super) struct Numbers<'a>(pub &'a [u8]);

impl Numbers<'_> {
    /// The next `width` bytes as a number, which is 0 when `width` is.
    pub(super) fn take(&mut self, width: u64) -> Option<u64> {
        let (number, rest) = self.0.split_at_checked(usize::try_from(width).ok()?)?;
        self.0 = rest;
        Some(number.iter().fold(0, |sum, &byte| sum << 8 | u64::from(byte)))
    }
}
