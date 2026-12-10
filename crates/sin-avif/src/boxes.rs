//! The few properties of an AVIF file's primary picture that avif-parse
//! does not give: its colour description, its rotation and its mirroring.

use image::DynamicImage;

use crate::Colours;

/// What the file says about its primary picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Properties {
    /// The ICC profile, if the file carries one.
    pub profile: Option<Vec<u8>>,
    /// The colour description, if the file gives one.
    pub cicp: Option<Cicp>,
    /// Quarter turns anticlockwise.
    pub turns: u8,
    /// The axis the picture is mirrored about, after it is turned.
    pub mirror: Option<Axis>,
}

/// A colour description by its code points (ITU-T H.273), as `nclx` gives
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cicp {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full: bool,
}

/// How the picture is mirrored, by the `imir` box's axis, read as libavif
/// and the HEIF standard of 2022 read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    /// Axis 0: top for bottom.
    TopForBottom,
    /// Axis 1: left for right.
    LeftForRight,
}

/// A box's kind and contents.
type Found<'a> = ([u8; 4], &'a [u8]);

impl Properties {
    /// The properties of the file's primary picture, or none if the file
    /// does not say.
    pub(super) fn of(file: &[u8]) -> Self {
        Self::read(file).unwrap_or_default()
    }

    fn read(file: &[u8]) -> Option<Self> {
        let meta = child(file, *b"meta")?.get(4..)?;
        let primary = primary_item(child(meta, *b"pitm")?)?;
        let shared = child(meta, *b"iprp")?;
        let all: Vec<Found<'_>> = boxes(child(shared, *b"ipco")?).collect();
        let mut properties = Self::default();
        for index in associations(child(shared, *b"ipma")?, primary)? {
            if let Some(&found) = usize::from(index).checked_sub(1).and_then(|at| all.get(at)) {
                properties.take(found);
            }
        }
        Some(properties)
    }

    fn take(&mut self, (kind, body): Found<'_>) {
        let first = body.first().copied();
        match &kind {
            b"colr" => self.colour(body),
            b"irot" => self.turns = first.map_or(0, |angle| angle & 3),
            b"imir" => {
                let axis =
                    |axis: u8| if axis & 1 == 0 { Axis::TopForBottom } else { Axis::LeftForRight };
                self.mirror = first.map(axis);
            }
            _ => {}
        }
    }

    fn colour(&mut self, body: &[u8]) {
        let rest = body.get(4..).unwrap_or_default();
        match body.get(..4) {
            Some(b"nclx") => self.cicp = cicp(rest),
            Some(b"prof" | b"rICC") => self.profile = Some(rest.to_vec()),
            _ => {}
        }
    }

    /// Where the colours come from: the profile, else the colour
    /// description unless it is sRGB's, else nothing, which means sRGB.
    pub(super) fn colours(&self) -> Option<Colours> {
        let described = || {
            let cicp = self.cicp?;
            let srgb_like = matches!(cicp.primaries, 1 | 2)
                && matches!(cicp.transfer, 1 | 2 | 6 | 13 | 14 | 15);
            let primaries =
                if cicp.primaries == 2 { 1 } else { u8::try_from(cicp.primaries).ok()? };
            let transfer =
                if cicp.transfer == 2 { 13 } else { u8::try_from(cicp.transfer).ok()? };
            (!srgb_like).then_some(Colours::Cicp { primaries, transfer })
        };
        self.profile.clone().map(Colours::Profile).or_else(described)
    }

    /// The picture turned, then mirrored, as the file says.
    pub(super) fn turned(&self, picture: DynamicImage) -> DynamicImage {
        let picture = match self.turns {
            1 => picture.rotate270(),
            2 => picture.rotate180(),
            3 => picture.rotate90(),
            _ => picture,
        };
        match self.mirror {
            Some(Axis::TopForBottom) => picture.flipv(),
            Some(Axis::LeftForRight) => picture.fliph(),
            None => picture,
        }
    }
}

fn cicp(body: &[u8]) -> Option<Cicp> {
    let full = body.get(6)? & 0x80 != 0;
    Some(Cicp { primaries: word(body, 0)?, transfer: word(body, 2)?, matrix: word(body, 4)?, full })
}

pub(super) fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

pub(super) fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The brands the `ftyp` box at the start of `bytes` names: its major brand
/// and the compatible ones.
pub(super) fn brands(bytes: &[u8]) -> impl Iterator<Item = &[u8; 4]> {
    let body = next_box(bytes).filter(|((kind, _), _)| kind == b"ftyp").map(|((_, body), _)| body);
    let body = body.unwrap_or_default();
    let major = body.get(..4).and_then(|brand| brand.try_into().ok());
    let compatible = body.get(8..).unwrap_or_default().as_chunks::<4>().0.iter();
    major.into_iter().chain(compatible)
}

/// Whether no box at the top of the file claims more than the file holds,
/// so no reader is led to set aside room for more.
pub(super) fn fits(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    while rest.len() >= 8 {
        let Some((_, after)) = next_box(rest) else { return false };
        rest = after;
    }
    true
}

/// The boxes one after another in `bytes`, up to the first that is cut
/// short.
pub(super) fn boxes(bytes: &[u8]) -> impl Iterator<Item = Found<'_>> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let (found, after) = next_box(rest)?;
        rest = after;
        Some(found)
    })
}

fn next_box(bytes: &[u8]) -> Option<(Found<'_>, &[u8])> {
    let kind: [u8; 4] = bytes.get(4..8)?.try_into().ok()?;
    let (header, size) = match long(bytes, 0)? {
        0 => (8, bytes.len()),
        1 => (16, usize::try_from(u64::from_be_bytes(bytes.get(8..16)?.try_into().ok()?)).ok()?),
        size => (8, usize::try_from(size).ok()?),
    };
    let body = bytes.get(header..size)?;
    Some(((kind, body), &bytes[size..]))
}

fn child(bytes: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    boxes(bytes).find(|(found, _)| *found == kind).map(|(_, body)| body)
}

/// The primary item's id, from the `pitm` box.
fn primary_item(pitm: &[u8]) -> Option<u32> {
    if *pitm.first()? == 0 { word(pitm, 4).map(u32::from) } else { long(pitm, 4) }
}

/// The indices of the properties the `ipma` box gives the item `id`,
/// counted from one.
fn associations(ipma: &[u8], id: u32) -> Option<Vec<u16>> {
    let short_ids = *ipma.first()? == 0;
    let wide = ipma.get(3)? & 1 == 1;
    let size = if wide { 2 } else { 1 };
    let mut at = 8;
    for _ in 0..long(ipma, 4)? {
        let item = if short_ids { word(ipma, at).map(u32::from) } else { long(ipma, at) }?;
        at += if short_ids { 2 } else { 4 };
        let count = usize::from(*ipma.get(at)?);
        let indices = ipma.get(at + 1..at + 1 + count * size)?;
        if item == id {
            return Some(indices.chunks_exact(size).map(|index| index_of(index, wide)).collect());
        }
        at += 1 + count * size;
    }
    None
}

/// A property index without its "essential" bit.
pub(super) fn index_of(bytes: &[u8], wide: bool) -> u16 {
    match bytes {
        [high, low] if wide => u16::from_be_bytes([*high, *low]) & 0x7FFF,
        [one, ..] => u16::from(one & 0x7F),
        [] => 0,
    }
}
