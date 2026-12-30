//! A small picture spread over a big one.

use sin_cast::{NearestFrom, SaturatingFrom};

use crate::develop::tile::{Tile, recoloured};

/// A small picture of `N` planes, read evenly at any size.
pub(in crate::develop) struct Field<const N: usize> {
    planes: [Vec<f32>; N],
    width: usize,
}

/// Where pixels are read from along a field's row: for each, the column
/// before it and how far it is to the next.
type Columns = Vec<(usize, f32)>;

impl<const N: usize> Field<N> {
    /// The field of these planes, `width` across.
    pub(in crate::develop) fn new(planes: [Vec<f32>; N], width: usize) -> Self {
        Self { planes, width: width.max(1) }
    }

    /// Changes each colour of a tile, given where the middle of its pixel
    /// is, by the values over it, the field lying over the whole picture.
    pub(in crate::develop) fn over(
        &self,
        tile: &mut Tile,
        change: impl Fn((f32, f32), [f32; 3], [f32; N]) -> [f32; 3],
    ) {
        let height = self.planes.first().map_or(0, Vec::len) / self.width;
        let step = |small: usize, whole: u32| f32::nearest_from(small) / f32::nearest_from(whole);
        let (across, down) = (step(self.width, tile.whole.0), step(height, tile.whole.1));
        let (columns, top) = (tile.columns(), tile.part.corner.1);
        let places = self.columns(&columns, across);
        let mut values = [const { Vec::new() }; N];
        for (row, y) in tile.rows().zip(top..) {
            let y = f32::nearest_from(y) + 0.5;
            self.along(y.mul_add(down, -0.5), &places, &mut values);
            let beside = values.each_ref().map(Vec::as_slice);
            recoloured(row, (&columns, beside), |x, rgb, values| change((x, y), rgb, values));
        }
    }

    /// Where pixels whose middles are at `middles` are read from, the
    /// field's pixels `step` as many as theirs.
    pub(super) fn columns(&self, middles: &[f32], step: f32) -> Columns {
        let last = f32::nearest_from(self.width - 1);
        let place = |middle: &f32| {
            let at = middle.mul_add(step, -0.5).clamp(0.0, last);
            (usize::saturating_from(at), at.fract())
        };
        middles.iter().map(place).collect()
    }

    /// The values `y` rows down the field at each of `places`, blended from
    /// the four round it, in `out`; past an edge, the edge's carry on.
    pub(super) fn along(&self, y: f32, places: &Columns, out: &mut [Vec<f32>; N]) {
        let y = y.max(0.0);
        let (row, share) = (usize::saturating_from(y), y.fract());
        for (plane, out) in self.planes.iter().zip(out) {
            let last = (plane.len() / self.width).saturating_sub(1);
            let line = |row: usize| plane.chunks(self.width).nth(row.min(last)).unwrap_or_default();
            let pairs = line(row).iter().zip(line(row + 1));
            let mut level: Vec<f32> =
                pairs.map(|(up, down)| (down - up).mul_add(share, *up)).collect();
            level.extend(level.last().copied());
            out.clear();
            out.extend(places.iter().map(|place| between(&level, *place)));
        }
    }
}

/// A line's value this far from the one in a column to the next.
fn between(line: &[f32], (column, share): (usize, f32)) -> f32 {
    let pair = line.get(column..).and_then(|rest| rest.first_chunk());
    let [near, next] = pair.copied().unwrap_or_default();
    (next - near).mul_add(share, near)
}
