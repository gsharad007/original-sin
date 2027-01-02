//! Where the blocks of each colour lie.

use super::blocks::Slowest;
use super::header::Header;
use super::light;

/// How many pixels a block has across at each size there is.
const SCALES: [usize; 3] = [1, 2, 4];

/// The pixels of each colour, whole blocks of them.
pub(super) type Planes = Vec<Vec<u8>>;

/// How large the small picture is, and how it is laid out.
pub(super) struct Layout {
    /// How many pixels a block has across: one, two or four.
    pub scale: usize,
    pub size: (usize, usize),
    /// How many units there are in a row, and how many rows.
    pub across: usize,
    down: usize,
    /// How many blocks of each colour a unit has, across and down.
    parts: Vec<(usize, usize)>,
    /// The most any colour has.
    pub most: (usize, usize),
}

impl Layout {
    /// The smallest at least `side` across or down, if that is not whole.
    pub(super) fn new(header: &Header<'_>, side: u32) -> Option<Self> {
        let (side, (width, height)) = (usize::try_from(side).ok()?, header.size);
        let small = |scale: &usize| ((width * scale).div_ceil(8), (height * scale).div_ceil(8));
        let is_enough = |scale: &usize| small(scale).0 >= side || small(scale).1 >= side;
        let scale = SCALES.into_iter().find(is_enough)?;
        let parts = units(header);
        let most = (parts.iter().map(|part| part.0).max()?, parts.iter().map(|part| part.1).max()?);
        let (across, down) = (width.div_ceil(8 * most.0), height.div_ceil(8 * most.1));
        Some(Self { scale, size: small(&scale), across, down, parts, most })
    }

    pub(super) const fn units(&self) -> usize {
        self.across * self.down
    }

    /// Whether there is data enough for every block, which takes two codes of
    /// a bit at the least, so that no room is made for what is not there.
    pub(super) fn may_come_from(&self, data: &[u8]) -> bool {
        let unit: usize = self.parts.iter().map(|(across, down)| across * down).sum();
        self.units() * unit <= 4 * data.len()
    }

    /// How many blocks of one colour a unit has, across and down.
    pub(super) fn blocks(&self, part: usize) -> (usize, usize) {
        self.parts.get(part).copied().unwrap_or((1, 1))
    }

    /// How many pixels a row of one colour has.
    pub(super) fn stride(&self, part: usize) -> usize {
        self.across * self.scale * self.blocks(part).0
    }

    /// How many pixels of one colour a row of units has.
    fn pixels(&self, part: usize) -> usize {
        self.stride(part) * self.scale * self.blocks(part).1
    }

    /// Where among its colour's pixels a block of a unit starts.
    #[inline]
    fn start(&self, (part, unit, block): (usize, usize, usize)) -> usize {
        let (wide, high) = self.blocks(part);
        let row = unit / self.across * high + block / wide;
        let column = unit % self.across * wide + block % wide;
        (row * self.stride(part) + column) * self.scale
    }

    pub(super) fn empty(&self) -> Planes {
        (0..self.parts.len()).map(|part| vec![0; self.pixels(part) * self.down]).collect()
    }

    /// The planes shared out, so many rows of units to each share.
    pub(super) fn shared<'a>(&'a self, planes: &'a mut Planes, rows: usize) -> Vec<Share<'a>> {
        let empty = |_| Share { layout: self, planes: Vec::new() };
        let mut shares: Vec<Share<'_>> = (0..self.down.div_ceil(rows)).map(empty).collect();
        for (part, plane) in planes.iter_mut().enumerate() {
            let chunks = plane.chunks_mut(self.pixels(part) * rows);
            shares.iter_mut().zip(chunks).for_each(|(share, chunk)| share.planes.push(chunk));
        }
        shares
    }
}

/// Some rows of units of every colour.
pub(super) struct Share<'a> {
    layout: &'a Layout,
    planes: Vec<&'a mut [u8]>,
}

impl Share<'_> {
    /// How many units it has.
    pub(super) fn units(&self) -> usize {
        let pixels = self.planes.first().map_or(0, |plane| plane.len());
        pixels / self.layout.pixels(0).max(1) * self.layout.across
    }

    /// How many blocks of one colour a unit has.
    pub(super) fn blocks(&self, part: usize) -> usize {
        let (across, down) = self.layout.blocks(part);
        across * down
    }

    /// Draws one block of a unit's colour.
    #[inline]
    pub(super) fn put(&mut self, block: (usize, usize, usize), found: &Slowest) {
        let (start, stride) = (self.layout.start(block), self.layout.stride(block.0));
        let plane = self.planes.get_mut(block.0).and_then(|plane| plane.get_mut(start..));
        let plane = plane.unwrap_or_default();
        match self.layout.scale {
            1 => plane.iter_mut().take(1).for_each(|slot| *slot = light::one(found)),
            2 => put(plane, stride, light::four(found)),
            _ => put(plane, stride, light::sixteen(found)),
        }
    }
}

/// How many blocks of each colour a unit has, across and down.
fn units(header: &Header<'_>) -> Vec<(usize, usize)> {
    let parts: Vec<_> = header.parts.iter().map(|part| part.blocks).collect();
    // WHY: a picture of one colour is kept block by block whatever it says of units
    if parts.len() == 1 { vec![(1, 1)] } else { parts }
}

/// Puts a block of pixels at the start of `plane`.
fn put<const N: usize>(plane: &mut [u8], stride: usize, pixels: [[u8; N]; N]) {
    for (row, pixels) in plane.chunks_mut(stride).zip(pixels) {
        row.first_chunk_mut().into_iter().for_each(|slot| *slot = pixels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_two_bits_for_every_block_at_least() {
        let parts = vec![(2, 2), (1, 1), (1, 1)];
        let layout = Layout { scale: 1, size: (6, 4), across: 3, down: 2, parts, most: (2, 2) };
        // WHY: six units of six blocks take 72 bits
        assert!(layout.may_come_from(&[0; 9]) && !layout.may_come_from(&[0; 8]));
    }
}
