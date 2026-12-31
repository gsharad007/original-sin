//! The planes of a small JPEG put together as pixels.

use rayon::prelude::*;
use rayon::slice::ChunksMut;
use sin_cast::SaturatingFrom;

use super::Small;
use super::header::{Colours, Header};
use super::planes::{Layout, Planes};

/// The picture in its own colours, colours kept at half size blended.
pub(super) fn drawn(planes: &Planes, header: &Header<'_>, layout: &Layout) -> Small {
    let (width, height) = layout.size;
    let is_grey = header.colours == Colours::Grey;
    let across = if is_grey { width } else { 3 * width };
    let mut pixels = vec![0; across * height];
    let parts = planes.iter().enumerate();
    let parts: Vec<_> =
        parts.map(|(part, plane)| Plane::new(plane, part, (header, layout))).collect();
    filled(pixels.par_chunks_mut(across), &parts, header.colours);
    Small { size: (u32::saturating_from(width), u32::saturating_from(height)), is_grey, pixels }
}

/// Fills in the rows of the picture.
fn filled(rows: ChunksMut<'_, u8>, parts: &[Plane<'_>], colours: Colours) {
    rows.enumerate().for_each_init(Lines::default, |lines, (y, row)| {
        lines.iter_mut().zip(parts).for_each(|(line, part)| part.line(y, line));
        match colours {
            Colours::Grey => row.copy_from_slice(&lines[0]),
            Colours::Rgb => mixed(row, lines, |colours| colours),
            Colours::Ycc => mixed(row, lines, turned),
        }
    });
}

/// A row of each colour, as wide as the picture.
type Lines = [Vec<u8>; 3];

/// One colour, and how much smaller than the picture it is.
struct Plane<'a> {
    pixels: &'a [u8],
    stride: usize,
    size: (usize, usize),
    /// Whether it is half as wide, and half as high.
    is_half: (bool, bool),
}

impl<'a> Plane<'a> {
    fn new(pixels: &'a [u8], part: usize, (header, layout): (&Header<'_>, &Layout)) -> Self {
        let ((across, down), (wide, high)) = (layout.blocks(part), layout.most);
        let is_half = (across < wide, down < high);
        let small =
            |side: usize, is_half: bool| (side * layout.scale).div_ceil(8 << u32::from(is_half));
        let size = (small(header.size.0, is_half.0), small(header.size.1, is_half.1));
        Self { pixels, stride: layout.stride(part), size, is_half }
    }

    fn row(&self, y: usize) -> &[u8] {
        let start = y * self.stride;
        self.pixels.get(start..start + self.size.0).unwrap_or_default()
    }

    /// Its row for row `y` of the picture. Between two of its own rows, or
    /// two of its own pixels, the nearer counts three times the other.
    fn line(&self, y: usize, out: &mut Vec<u8>) {
        out.clear();
        if self.is_half.1 {
            let both = self.row(y / 2).iter().zip(self.row(self.beside(y)));
            self.across::<16>(both.map(|(&near, &far)| 3 * u32::from(near) + u32::from(far)), out);
        } else {
            self.across::<4>(self.row(y).iter().map(|&light| u32::from(light)), out);
        }
    }

    /// Its row on the other side of row `y` of the picture from the nearest.
    fn beside(&self, y: usize) -> usize {
        let near = y / 2;
        if y.is_multiple_of(2) { near.saturating_sub(1) } else { (near + 1).min(self.size.1 - 1) }
    }

    /// A row as wide as the picture. `OF` is what the light is in the end
    /// divided by, four times what its values are already.
    fn across<const OF: u32>(&self, row: impl Iterator<Item = u32> + Clone, out: &mut Vec<u8>) {
        if self.is_half.0 {
            spread::<OF>(row, out);
        } else {
            out.extend(row.map(|sum| light::<OF>(4 * sum)));
        }
    }
}

fn light<const OF: u32>(sum: u32) -> u8 {
    u8::saturating_from((sum + OF / 2) / OF)
}

/// A row made twice as wide.
fn spread<const OF: u32>(row: impl Iterator<Item = u32> + Clone, out: &mut Vec<u8>) {
    let ends = [row.clone().next(), row.clone().last()].map(Option::unwrap_or_default);
    out.push(light::<OF>(4 * ends[0]));
    let pairs = row.clone().zip(row.skip(1));
    out.extend(pairs.flat_map(|(one, two)| [3 * one + two, 3 * two + one].map(light::<OF>)));
    out.push(light::<OF>(4 * ends[1]));
}

/// The colours of each pixel put together.
fn mixed(row: &mut [u8], lines: &Lines, turned: impl Fn([u8; 3]) -> [u8; 3]) {
    let [one, two, three] = lines;
    let colours = one.iter().zip(two).zip(three);
    for (pixel, ((one, two), three)) in row.as_chunks_mut().0.iter_mut().zip(colours) {
        *pixel = turned([*one, *two, *three]);
    }
}

/// Red, green and blue from brightness and colour differences (ITU-R
/// BT.601), worked out in 2^20ths.
#[inline]
fn turned([light, blue, red]: [u8; 3]) -> [u8; 3] {
    let light = (i32::from(light) << 20) + (1 << 19);
    let (blue, red) = (i32::from(blue) - 128, i32::from(red) - 128);
    let level = |value: i32| u8::saturating_from(value >> 20);
    let green = light - 360_857 * blue - 748_830 * red;
    [level(light + 1_470_104 * red), level(green), level(light + 1_858_077 * blue)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_rounded_to_the_nearest_level() {
        let found = [[100, 128, 128], [100, 129, 128], [100, 128, 129], [100, 126, 130]];
        let expected = [[100, 100, 100], [100, 100, 102], [101, 99, 100], [103, 99, 96]];
        assert_eq!(found.map(turned), expected);
    }
}
