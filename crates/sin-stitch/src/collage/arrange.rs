//! Where each photo goes in a grid or a mosaic, in pixels.

use super::whole;

/// A space in the collage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Its left edge, in pixels.
    pub x: u32,
    /// Its top edge, in pixels.
    pub y: u32,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
}

/// The shape most photos have, width to height, which grid spaces aim for.
const PHOTO: f64 = 4.0 / 3.0;

/// Rows of equal spaces with as many photos in each as can be, the spaces
/// shaped like photos; a row with one fewer has wider spaces.
#[must_use]
pub fn grid(count: usize, size: (u32, u32), gap: u32) -> Vec<Cell> {
    let count = count.max(1);
    let rows = (1..=count)
        .min_by(|&a, &b| misfit(count, a, size).total_cmp(&misfit(count, b, size)))
        .unwrap_or(1);
    let heights = vec![1.0; rows];
    let tops = spans(&heights, size.1, gap);
    tops.into_iter()
        .enumerate()
        .flat_map(|(row, (y, height))| {
            let across = count * (row + 1) / rows - count * row / rows;
            spans(&vec![1.0; across], size.0, gap).into_iter().map(move |(x, width)| Cell {
                x,
                y,
                width,
                height,
            })
        })
        .collect()
}

/// How far from a photo's shape the worst space is with `rows` rows, whose
/// rows hold the photos shared out as evenly as they go.
fn misfit(count: usize, rows: usize, (width, height): (u32, u32)) -> f64 {
    let off = |across: usize| {
        let shape = (f64::from(width) / ratio(across.max(1))) / (f64::from(height) / ratio(rows));
        (shape / PHOTO).ln().abs()
    };
    off(count / rows).max(off(count.div_ceil(rows)))
}

/// Rows of photos at their own shapes (width over height in `shapes`).
///
/// Each row fills the width, and there are as many rows as brings the whole
/// nearest the collage's height. The rows are then stretched to fill it, so
/// the photos are cropped a little.
#[must_use]
pub fn mosaic(shapes: &[f64], size: (u32, u32), gap: u32) -> Vec<Cell> {
    if shapes.is_empty() {
        return Vec::new();
    }
    let rows = (1..=shapes.len())
        .map(|count| split(shapes, count))
        .min_by(|a, b| overflow(a, size, gap).total_cmp(&overflow(b, size, gap)))
        .unwrap_or_default();
    let heights: Vec<f64> = rows.iter().map(|row| 1.0 / row.iter().sum::<f64>()).collect();
    spans(&heights, size.1, gap)
        .into_iter()
        .zip(&rows)
        .flat_map(|((y, height), row)| {
            spans(row, size.0, gap).into_iter().map(move |(x, width)| Cell { x, y, width, height })
        })
        .collect()
}

/// Photos in order, cut into `count` rows of about equal total width.
fn split(shapes: &[f64], count: usize) -> Vec<Vec<f64>> {
    let each = shapes.iter().sum::<f64>() / ratio(count);
    let mut rows: Vec<Vec<f64>> = vec![Vec::new(); count];
    let mut before = 0.0;
    for &shape in shapes {
        let row = ((before + shape / 2.0) / each).floor();
        if let Some(row) = rows.get_mut(index(row).min(count.saturating_sub(1))) {
            row.push(shape);
        }
        before += shape;
    }
    rows.retain(|row| !row.is_empty());
    rows
}

/// How far the rows' natural height is from the collage's, as a ratio.
fn overflow(rows: &[Vec<f64>], (width, height): (u32, u32), gap: u32) -> f64 {
    let natural: f64 = rows
        .iter()
        .map(|row| {
            f64::from(width.saturating_sub(gap * (count(row.len()) + 1))) / row.iter().sum::<f64>()
        })
        .sum();
    let room = f64::from(height.saturating_sub(gap * (count(rows.len()) + 1)));
    (natural / room.max(1.0)).ln().abs()
}

/// Cuts `length` into parts in proportion to `weights`, with `gap` around
/// and between them: where each starts, and how long it is.
fn spans(weights: &[f64], length: u32, gap: u32) -> Vec<(u32, u32)> {
    let room = f64::from(length.saturating_sub(gap * (count(weights.len()) + 1)));
    let total: f64 = weights.iter().sum();
    let mut start = 0.0;
    weights
        .iter()
        .enumerate()
        .map(|(n, weight)| {
            let from = whole(start) + gap * (count(n) + 1);
            start += room * weight / total;
            (from, whole(start) + gap * (count(n) + 1) - from)
        })
        .collect()
}

fn ratio(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn index(value: f64) -> usize {
    usize::try_from(whole(value)).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spaces lie inside the collage, never overlap and leave the gap
    /// between them and at the edges.
    fn tidy(cells: &[Cell], (width, height): (u32, u32), gap: u32) -> bool {
        let inside = cells.iter().all(|c| {
            c.x >= gap
                && c.y >= gap
                && c.x + c.width + gap <= width
                && c.y + c.height + gap <= height
        });
        let apart = cells.iter().enumerate().all(|(n, a)| {
            cells[n + 1..].iter().all(|b| {
                a.x + a.width + gap <= b.x
                    || b.x + b.width + gap <= a.x
                    || a.y + a.height + gap <= b.y
                    || b.y + b.height + gap <= a.y
            })
        });
        inside && apart
    }

    #[test]
    fn a_grid_fills_rows_evenly_and_shares_out_the_odd_photo() {
        let cells = grid(5, (3000, 2000), 20);
        assert_eq!(cells.len(), 5);
        assert!(tidy(&cells, (3000, 2000), 20));
        let rows: Vec<u32> = cells.iter().map(|c| c.y).collect();
        assert_eq!(rows.iter().filter(|&&y| y == rows[0]).count(), 2);
        assert!(cells[0].width > cells[4].width);
        let last = cells[4];
        assert_eq!(last.x + last.width + 20, 3000);
        assert_eq!(grid(0, (1000, 1000), 0).len(), 1);
    }

    #[test]
    fn grid_spaces_are_shaped_like_photos() {
        for count in [1, 2, 4, 9, 12, 30] {
            for size in [(3000, 2000), (2000, 3000), (3000, 3000)] {
                let cells = grid(count, size, 10);
                assert!(tidy(&cells, size, 10), "{count} {size:?}");
                let worst = cells
                    .iter()
                    .map(|c| (f64::from(c.width) / f64::from(c.height) / PHOTO).ln().abs())
                    .fold(0.0, f64::max);
                assert!(count == 1 || worst < 0.9, "{count} in {size:?}: {worst}");
            }
        }
    }

    #[test]
    fn a_mosaic_keeps_order_and_shapes_and_fills_the_picture() {
        let shapes = [1.5, 0.75, 1.5, 1.0, 1.5, 0.66, 1.33];
        let size = (3000, 2000);
        let cells = mosaic(&shapes, size, 12);
        assert_eq!(cells.len(), shapes.len());
        assert!(tidy(&cells, size, 12));
        let bottom = cells.iter().map(|c| c.y + c.height).max();
        assert_eq!(bottom, Some(2000 - 12));
        let reading: Vec<(u32, u32)> = cells.iter().map(|c| (c.y, c.x)).collect();
        assert!(reading.windows(2).all(|pair| pair[0] < pair[1]));
        for (cell, shape) in cells.iter().zip(shapes) {
            let drawn = f64::from(cell.width) / f64::from(cell.height);
            assert!((drawn / shape).ln().abs() < 0.35, "{drawn} for {shape}");
        }
        assert_eq!(mosaic(&[], size, 0), Vec::<Cell>::new());
    }

    #[test]
    fn one_very_wide_photo_still_makes_a_row() {
        let cells = mosaic(&[8.0, 1.0, 1.0], (2000, 2000), 0);
        assert_eq!(cells.len(), 3);
        assert!(tidy(&cells, (2000, 2000), 0));
        assert_eq!(split(&[8.0, 1.0, 1.0], 3).len(), 2);
    }
}
