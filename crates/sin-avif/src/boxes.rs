//! Walking the boxes of an AVIF file, and what an item's properties say:
//! its size, its colour description, whether it is an alpha plane, its
//! clean aperture, its rotation and its mirroring, and how bright it was
//! mastered.

use image::DynamicImage;

use crate::Colours;

/// What the file says about one of its pictures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Properties {
    /// The picture's width and height, as `ispe` gives them.
    pub size: Option<(u32, u32)>,
    /// The ICC profile, if the file carries one.
    pub profile: Option<Vec<u8>>,
    /// The colour description, if the file gives one.
    pub cicp: Option<Cicp>,
    /// Whether the picture is another's alpha plane.
    pub alpha: bool,
    /// The part of the picture to show, if not all of it.
    pub clean: Option<Clean>,
    /// Quarter turns anticlockwise.
    pub turns: u8,
    /// The axis the picture is mirrored about, after it is turned.
    pub mirror: Option<Axis>,
    /// The brightest light in the picture, in nits: what `clli` says, else
    /// the brightest the mastering display gave, by `mdcv`.
    pub brightest: Option<u32>,
}

/// A clean aperture (`clap`): its width and height, and how far its
/// centre lies from the picture's, each a fraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Clean {
    pub width: (u32, u32),
    pub height: (u32, u32),
    pub across: (i32, u32),
    pub down: (i32, u32),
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
pub(super) type Found<'a> = ([u8; 4], &'a [u8]);

/// The kinds of auxiliary picture that are alpha planes: AV1's and HEVC's.
const ALPHA: [&[u8]; 2] =
    [b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha", b"urn:mpeg:hevc:2015:auxid:1"];

impl Properties {
    /// The properties of the file's primary picture, or none if the file
    /// does not say.
    #[cfg(test)]
    pub(super) fn of(file: &[u8]) -> Self {
        let items = crate::items::Items::read(file);
        items.map(|items| items.properties(items.primary)).unwrap_or_default()
    }

    /// Takes in one property box.
    pub(super) fn take(&mut self, (kind, body): Found<'_>) {
        let first = body.first().copied();
        match &kind {
            b"ispe" => self.size = long(body, 4).zip(long(body, 8)),
            b"colr" => self.colour(body),
            b"auxC" => {
                let name = body.get(4..).unwrap_or_default();
                self.alpha =
                    ALPHA.contains(&name.split(|&byte| byte == 0).next().unwrap_or_default());
            }
            b"clap" => self.clean = clean(body),
            b"clli" | b"mdcv" => self.light(kind, body),
            b"irot" => self.turns = first.map_or(0, |angle| angle & 3),
            b"imir" => {
                let axis =
                    |axis: u8| if axis & 1 == 0 { Axis::TopForBottom } else { Axis::LeftForRight };
                self.mirror = first.map(axis);
            }
            _ => {}
        }
    }

    /// The brightest light: what `clli` says the picture holds, in nits,
    /// before the brightest its mastering display gave, which `mdcv` says
    /// in ten-thousandths of a nit. Nought means not known.
    fn light(&mut self, kind: [u8; 4], body: &[u8]) {
        let content = kind == *b"clli";
        let nits = if content {
            word(body, 0).map(u32::from)
        } else {
            long(body, 16).map(|bits| bits / 10_000)
        };
        if content || self.brightest.is_none() {
            self.brightest = nits.filter(|&nits| nits > 0).or(self.brightest);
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

    /// Where the colours come from, taken from `other` when this picture
    /// says nothing of them: a grid's tiles may carry what the grid lacks.
    pub(super) fn or_colours_of(mut self, other: &Self) -> Self {
        if self.profile.is_none() && self.cicp.is_none() {
            self.profile.clone_from(&other.profile);
            self.cicp = other.cicp;
        }
        self.brightest = self.brightest.or(other.brightest);
        self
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

    /// The picture cut to its clean aperture, then turned, then mirrored,
    /// as the file says, in the order HEIF gives them.
    pub(super) fn turned(&self, picture: DynamicImage) -> DynamicImage {
        let picture =
            match self.clean.and_then(|clean| clean.within(picture.width(), picture.height())) {
                Some((x, y, width, height)) => picture.crop_imm(x, y, width, height),
                None => picture,
            };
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

impl Clean {
    /// Where the clean aperture lies in a picture `width` by `height`:
    /// left, top, width and height in whole pixels; `None` unless it falls
    /// on whole pixels within the picture, as libavif asks.
    pub(super) fn within(self, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        let (left, wide) = span(width, self.width, self.across)?;
        let (top, high) = span(height, self.height, self.down)?;
        Some((left, top, wide, high))
    }
}

/// Where a span `length` long of a picture `whole` long starts, when its
/// centre is `off` from the picture's centre: the picture's centre is at
/// (whole - 1) / 2, so the span starts at (whole - length) / 2 + off.
fn span(whole: u32, (top, bottom): (u32, u32), (off, under): (i32, u32)) -> Option<(u32, u32)> {
    (bottom > 0 && under > 0 && top % bottom == 0).then_some(())?;
    let length = top / bottom;
    // WHY: wide enough that no file's numbers overflow
    let twice = (i128::from(whole) - i128::from(length)) * i128::from(under) + 2 * i128::from(off);
    let parts = 2 * i128::from(under);
    (twice % parts == 0).then_some(())?;
    let start = u32::try_from(twice / parts).ok()?;
    (length > 0 && start.checked_add(length)? <= whole).then_some((start, length))
}

fn clean(body: &[u8]) -> Option<Clean> {
    let signed = |at| long(body, at).map(|bits| i32::from_be_bytes(bits.to_be_bytes()));
    Some(Clean {
        width: (long(body, 0)?, long(body, 4)?),
        height: (long(body, 8)?, long(body, 12)?),
        across: (signed(16)?, long(body, 20)?),
        down: (signed(24)?, long(body, 28)?),
    })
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
    let (header, size) = header_and_size(bytes)?;
    let body = bytes.get(header..size)?;
    Some(((kind, body), bytes.get(size..)?))
}

/// How long the box's header is, and the whole box: size 0 runs to the
/// end, size 1 is given again in 64 bits.
fn header_and_size(bytes: &[u8]) -> Option<(usize, usize)> {
    match long(bytes, 0)? {
        0 => Some((8, bytes.len())),
        1 => {
            let size = u64::from_be_bytes(bytes.get(8..16)?.try_into().ok()?);
            Some((16, usize::try_from(size).ok()?))
        }
        size => Some((8, usize::try_from(size).ok()?)),
    }
}

/// The first box of `kind` in `bytes`.
pub(super) fn child(bytes: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    boxes(bytes).find(|(found, _)| *found == kind).map(|(_, body)| body)
}

/// A property index without its "essential" bit.
pub(super) fn index_of(bytes: &[u8], wide: bool) -> u16 {
    match bytes {
        [high, low] if wide => u16::from_be_bytes([*high, *low]) & 0x7FFF,
        [one, ..] => u16::from(one & 0x7F),
        [] => 0,
    }
}
