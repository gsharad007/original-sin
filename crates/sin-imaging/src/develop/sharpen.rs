use rayon::prelude::*;

use super::{BATCH, Deep, clamped};

/// An unsharp mask: each pixel pushed away from its blurred surroundings.
pub(super) fn sharpened(mut pixels: Deep, amount: u8) -> Deep {
    if amount == 0 {
        return pixels;
    }
    let blurred = soft(&pixels);
    let strength = f64::from(amount) / 50.0;
    pixels.par_chunks_mut(BATCH).zip(blurred.par_chunks(BATCH)).for_each(|(batch, soft)| {
        for (pixel, around) in batch.as_chunks_mut::<4>().0.iter_mut().zip(soft.as_chunks::<4>().0)
        {
            for (value, &blur) in pixel[..3].iter_mut().zip(&around[..3]) {
                let level = f64::from(*value);
                *value = clamped((level - f64::from(blur)).mul_add(strength, level));
            }
        }
    });
    pixels
}

/// A Gaussian of about 1.2 pixels, in 256ths, which sums to 256.
const SOFT: [u32; 7] = [4, 21, 60, 86, 60, 21, 4];

/// The pixels blurred a little: across each row, then down each column,
/// a whole row at a time so that the work runs in order through memory.
/// Alpha is blurred too; only the colour is used.
pub(super) fn soft(pixels: &Deep) -> Deep {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 0 || height == 0 {
        return pixels.clone();
    }
    let row = 4 * usize::try_from(width).unwrap_or(1);
    let mut across = pixels.clone();
    across.par_chunks_mut(row).zip(pixels.par_chunks(row)).for_each(|(out, line)| {
        let padded = padded(line);
        weighed((0..SOFT.len()).map(|tap| padded.get(4 * tap..).unwrap_or_default()), out);
    });
    let rows = usize::try_from(height).unwrap_or(1);
    let (mut down, source) = (across.clone(), across.as_raw());
    down.par_chunks_mut(row).enumerate().for_each(|(y, out)| {
        let line = |tap: usize| (y + tap).saturating_sub(3).min(rows.saturating_sub(1)) * row;
        let read = |tap: usize| source.get(line(tap)..).and_then(|s| s.get(..row));
        weighed((0..SOFT.len()).map(|tap| read(tap).unwrap_or_default()), out);
    });
    down
}

/// A row of pixels with its first and last repeated three times beyond its
/// ends, so that every tap of [`SOFT`] reads a pixel.
fn padded(line: &[u16]) -> Vec<u16> {
    let ends = line.get(..4).zip(line.get(line.len().saturating_sub(4)..));
    let Some((first, last)) = ends else { return line.to_vec() };
    [first, first, first, line, last, last, last].concat()
}

/// [`SOFT`] laid over seven lines of values, one a tap, into `out`.
pub(super) fn weighed<'a>(lines: impl Iterator<Item = &'a [u16]>, out: &mut [u16]) {
    let mut sums = vec![0_u32; out.len()];
    for (line, weight) in lines.zip(SOFT) {
        for (sum, &level) in sums.iter_mut().zip(line) {
            *sum += weight * u32::from(level);
        }
    }
    for (value, sum) in out.iter_mut().zip(sums) {
        *value = u16::try_from((sum + 128) / 256).unwrap_or(u16::MAX);
    }
}
