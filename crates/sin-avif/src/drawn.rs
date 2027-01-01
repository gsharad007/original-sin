//! Decoded planes drawn as RGB, a row at a time on every core.

use rayon::prelude::*;
use sin_cast::SaturatingFrom;

use super::planes::{Chroma, Samples};
use super::yuv::{Levels, Matrix};

/// The numbers of one row of pixels: at first luma and the two colour
/// differences as they were coded, then red, green and blue, and opacity,
/// from 0 to 1.
#[derive(Default)]
struct Lines {
    channels: [Vec<f32>; 4],
    spare: Vec<f32>,
}

/// Reads the colours of a decoded picture.
pub(super) struct Reader {
    pub luma: Samples,
    pub chroma: Option<Chroma>,
    pub alpha: Option<(Samples, Levels)>,
    pub levels: Levels,
    pub matrix: Matrix,
    pub premultiplied: bool,
}

impl Reader {
    /// The colours along row `y`, with opacity if there is some.
    fn line(&self, y: usize, lines: &mut Lines) {
        self.colours(y, lines);
        let [red, green, blue, opacity] = &mut lines.channels;
        if let Some((alpha, levels)) = &self.alpha {
            alpha.line(y, opacity);
            levels.lights(opacity);
            kept_within(opacity);
            let colours = [red, green, blue].into_iter().filter(|_| self.premultiplied);
            colours.for_each(|colour| divided(colour, opacity));
        }
    }

    fn colours(&self, y: usize, Lines { channels, spare }: &mut Lines) {
        let [red, green, blue, _] = channels;
        self.luma.line(y, red);
        if let Some(chroma) = &self.chroma {
            chroma.line(y, ([green, blue], spare));
            self.matrix.line(self.levels, [red, green, blue]);
        } else {
            self.levels.lights(red);
            green.copy_from_slice(red);
            blue.copy_from_slice(red);
        }
    }
}

/// Opacities brought between 0 and 1.
fn kept_within(opacity: &mut [f32]) {
    for light in opacity {
        *light = light.clamp(0.0, 1.0);
    }
}

/// Takes out the opacity a colour was multiplied by.
fn divided(colour: &mut [f32], opacity: &[f32]) {
    let lights = colour.iter_mut().zip(opacity);
    lights.for_each(|(light, &by)| *light /= if by > 0.0 { by } else { 1.0 });
}

/// A picture's tiles, row by row, and how they are laid out.
pub(super) struct Drawing {
    pub tiles: Vec<Reader>,
    /// The size of each tile.
    pub tile: (u32, u32),
    pub columns: usize,
    /// The size of the whole, which tiles at the right and bottom may
    /// overhang.
    pub size: (u32, u32),
}

impl Drawing {
    /// Every pixel's `N` channels, each scaled.
    pub(super) fn filled<T, const N: usize>(&self, scale: impl Fn(f32) -> T + Sync) -> Vec<T>
    where
        T: Copy + Default + Send,
    {
        let across = N * usize::saturating_from(self.size.0);
        let mut out = vec![T::default(); across * usize::saturating_from(self.size.1)];
        let rows = out.par_chunks_mut(across.max(1)).enumerate();
        rows.for_each_init(|| self.lines(), |lines, row| self.row::<T, N>(row, (lines, &scale)));
        out
    }

    /// Room for one row of a tile.
    fn lines(&self) -> Lines {
        // WHY: colours half as wide are spread in pairs, which may reach past the last pixel
        let across = usize::saturating_from(self.tile.0) + 2;
        Lines { channels: [(); 4].map(|()| vec![0.0; across]), ..Lines::default() }
    }

    /// A row of pixels, from all the tiles it crosses.
    fn row<T, const N: usize>(
        &self,
        (y, row): (usize, &mut [T]),
        (lines, scale): (&mut Lines, impl Fn(f32) -> T),
    ) {
        let side = |side: u32| usize::saturating_from(side.max(1));
        let (across, down) = (side(self.tile.0), side(self.tile.1));
        let tiles = self.tiles.iter().skip(y / down * self.columns);
        for (tile, row) in tiles.zip(row.chunks_mut(across * N)) {
            tile.line(y % down, lines);
            mixed::<T, N>(row, &lines.channels, &scale);
        }
    }
}

/// Pixels put together from a row of each channel.
fn mixed<T, const N: usize>(row: &mut [T], channels: &[Vec<f32>; 4], scale: impl Fn(f32) -> T) {
    let [red, green, blue, opacity] = channels;
    let pixels = row.as_chunks_mut::<N>().0.iter_mut().zip(red).zip(green).zip(blue).zip(opacity);
    pixels.for_each(|((((pixel, red), green), blue), opacity)| {
        let channels = [red, green, blue, opacity];
        pixel.iter_mut().zip(channels).for_each(|(slot, light)| *slot = scale(*light));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_is_taken_out_of_colours_but_where_nothing_shows() {
        let mut opacity = [-0.5, 0.0, 0.5, 1.5];
        kept_within(&mut opacity);
        assert_eq!(opacity, [0.0, 0.0, 0.5, 1.0]);
        let mut colour = [0.25; 4];
        divided(&mut colour, &opacity);
        assert_eq!(colour, [0.25, 0.25, 0.5, 0.25]);
    }

    #[test]
    fn rows_have_room_for_a_pair_past_the_last_pixel() {
        let drawing = Drawing { tiles: Vec::new(), tile: (5, 1), columns: 1, size: (5, 1) };
        assert!(drawing.lines().channels.iter().all(|channel| channel.len() == 7));
    }
}
