//! What a JPEG says about itself before its picture.

use sin_raw::coded::Table;

/// One colour of the picture.
pub(super) struct Part {
    name: u8,
    /// How many blocks of it a unit has, across and down.
    pub blocks: (usize, usize),
    /// How coarsely each frequency is kept, in the file's order.
    pub steps: [u16; 64],
    /// The codes of its blocks' levels, and those of their details.
    pub level: Table,
    pub detail: Table,
}

/// How the colours are to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Colours {
    Grey,
    Rgb,
    /// Brightness and two colour differences.
    Ycc,
}

pub(super) struct Header<'a> {
    pub size: (usize, usize),
    pub parts: Vec<Part>,
    pub colours: Colours,
    /// How many units there are from one restart marker to the next, or
    /// nought where there are none.
    pub restart: usize,
    /// The coded picture and all that follows it.
    pub data: &'a [u8],
}

/// What the segments read so far say.
#[derive(Default)]
struct Said<'a> {
    frame: Option<&'a [u8]>,
    steps: [Option<[u16; 64]>; 4],
    /// The codes of levels, then those of details.
    codes: [[Option<Table>; 4]; 2],
    restart: usize,
    is_jfif: bool,
    /// How Adobe's programs say the colours are kept.
    adobe: Option<u8>,
}

/// Reads the segments up to the picture, unless there is one that small
/// pictures are not made from.
pub(super) fn read(bytes: &[u8]) -> Option<Header<'_>> {
    let mut said = Said::default();
    let (mut marker, mut body, mut after) = segment(bytes.strip_prefix(&[0xFF, 0xD8])?)?;
    while marker != 0xDA {
        said.heard(marker, body)?;
        (marker, body, after) = segment(after)?;
    }
    said.header(body, after)
}

/// The marker of the next segment, what that holds, and all after it.
fn segment(mut rest: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    while let [0xFF, 0xFF, ..] = rest {
        rest = rest.get(1..)?;
    }
    let &[0xFF, marker, high, low, ..] = rest else { return None };
    let end = 2 + usize::from(u16::from_be_bytes([high, low]));
    Some((marker, rest.get(4..end)?, rest.get(end..)?))
}

/// How coarsely each frequency is kept, in one byte each or two, and what
/// comes after that.
fn coarseness(kind: u8, body: &[u8]) -> Option<([u16; 64], &[u8])> {
    if kind == 0 {
        let (steps, rest) = body.split_first_chunk::<64>()?;
        return Some((steps.map(u16::from), rest));
    }
    let (steps, rest) = body.split_first_chunk::<128>().filter(|_| kind == 1)?;
    let step = |at| steps.as_chunks().0.get(at).map_or(0, |pair| u16::from_be_bytes(*pair));
    Some((std::array::from_fn(step), rest))
}

impl<'a> Said<'a> {
    fn heard(&mut self, marker: u8, body: &'a [u8]) -> Option<()> {
        match marker {
            0xC0..=0xC1 if self.frame.is_none() => self.frame = Some(body),
            0xC4 | 0xDB => self.tables(marker, body)?,
            0xDD => self.restart = usize::from(u16::from_be_bytes(*body.first_chunk()?)),
            // WHY: the profile and the turn are read from before the frame, where all but strange files have them
            0xE0..=0xFE if self.frame.is_none() => self.told(marker, body)?,
            _ => return None,
        }
        Some(())
    }

    fn tables(&mut self, marker: u8, body: &'a [u8]) -> Option<()> {
        if marker == 0xC4 { self.codes(body) } else { self.steps(body) }
    }

    /// Takes in what a program says in a segment of its own, or a comment.
    fn told(&mut self, marker: u8, body: &[u8]) -> Option<()> {
        match marker {
            0xF0..=0xFD => return None,
            0xE0 => self.is_jfif |= body.starts_with(b"JFIF\0"),
            0xEE if body.starts_with(b"Adobe") => self.adobe = body.get(11).copied(),
            _ => {}
        }
        Some(())
    }

    fn steps(&mut self, mut body: &[u8]) -> Option<()> {
        while let Some((&kind, rest)) = body.split_first() {
            let (steps, rest) = coarseness(kind >> 4, rest)?;
            *self.steps.get_mut(usize::from(kind & 15))? = Some(steps);
            body = rest;
        }
        Some(())
    }

    fn codes(&mut self, mut body: &[u8]) -> Option<()> {
        while let Some((&kind, rest)) = body.split_first() {
            let (counts, rest) = rest.split_at_checked(16)?;
            let symbols = counts.iter().map(|&count| usize::from(count)).sum();
            let tables = self.codes.get_mut(usize::from(kind >> 4))?;
            let table = tables.get_mut(usize::from(kind & 15))?;
            *table = Some(Table::new(counts, rest.get(..symbols)?)?);
            body = rest.get(symbols..)?;
        }
        Some(())
    }

    /// Everything that is needed, once the picture itself has come: all its
    /// colours in one go, each eight bits and complete.
    fn header(self, scan: &[u8], data: &'a [u8]) -> Option<Header<'a>> {
        let &[8, h1, h0, w1, w0, _, ref parts @ ..] = self.frame? else { return None };
        let parts = self.parts(parts.as_chunks().0, scan)?;
        let length = |high, low| usize::from(u16::from_be_bytes([high, low]));
        let (size, colours) = ((length(w1, w0), length(h1, h0)), self.colours(&parts)?);
        (size.0 > 0 && size.1 > 0).then_some(())?;
        Some(Header { size, parts, colours, restart: self.restart, data })
    }

    /// The colours as the frame and the scan name them, if the scan has them
    /// all whole.
    fn parts(&self, parts: &[[u8; 3]], scan: &[u8]) -> Option<Vec<Part>> {
        let (count, scanned) = scan.split_first()?;
        let (scanned, rest) = scanned.split_at_checked(2 * usize::from(*count))?;
        (parts.len() == usize::from(*count) && rest == [0, 63, 0]).then_some(())?;
        let parts = parts.iter().zip(scanned.as_chunks().0);
        parts.map(|(part, scan)| self.part(*part, *scan)).collect()
    }

    fn part(&self, [name, blocks, steps]: [u8; 3], [scanned, codes]: [u8; 2]) -> Option<Part> {
        let (across, down) = (usize::from(blocks >> 4), usize::from(blocks & 15));
        let is_usual = name == scanned && matches!(across, 1 | 2) && matches!(down, 1 | 2);
        is_usual.then_some(())?;
        let steps = (*self.steps.get(usize::from(steps))?)?;
        let [levels, details] = &self.codes;
        let level = levels.get(usize::from(codes >> 4))?.clone()?;
        let detail = details.get(usize::from(codes & 15))?.clone()?;
        Some(Part { name, blocks: (across, down), steps, level, detail })
    }

    /// How the colours are kept, by their names or by what the file says.
    fn colours(&self, parts: &[Part]) -> Option<Colours> {
        let [one, two, three] = parts else { return (parts.len() == 1).then_some(Colours::Grey) };
        match ([one.name, two.name, three.name], self.is_jfif, self.adobe) {
            ([1, 34, 35] | [b'r', b'g', b'b'], ..) => None,
            ([b'R', b'G', b'B'], ..) => Some(Colours::Rgb),
            ([1, 2, 3], ..) | (_, true, _) | (_, false, None | Some(1)) => Some(Colours::Ycc),
            (_, false, Some(0)) => Some(Colours::Rgb),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
