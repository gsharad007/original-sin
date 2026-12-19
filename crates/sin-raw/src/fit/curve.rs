use sin_cast::{NearestFrom, SaturatingFrom};

use super::{FEWEST, KNOTS, Model};

/// The tone curve: the JPEG's level against the matrix's light, averaged
/// in bins spaced evenly by stops and made to rise.
pub(super) fn curve(
    model: &Model,
    light: &[([f64; 4], f64)],
    looks: &[[f64; 3]],
) -> Option<Vec<(f64, f64)>> {
    let mut points: Vec<(f64, f64, f64)> = light
        .iter()
        .zip(looks)
        .filter(|((_, weight), _)| *weight > 0.0)
        .flat_map(|((camera, weight), look)| {
            let made = model.linear(camera);
            made.into_iter().zip(*look).map(move |(m, l)| (m, l, *weight))
        })
        .filter(|(x, _, _)| *x > 1e-5)
        .map(|(x, y, w)| (x.log2(), y, w))
        .collect();
    if points.len() < FEWEST {
        return None;
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    knots(&binned(&points))
}

/// Points of stops of light, level and weight, sorted by light, summed
/// into bins of light and level, each with its weight.
fn binned(points: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> {
    let last = f64::nearest_from(points.len().saturating_sub(1));
    let at = |share: f64| points.get(usize::saturating_from(last * share)).map_or(0.0, |p| p.0);
    let (low, high) = (at(0.005), at(0.995));
    let width = ((high - low) / f64::nearest_from(KNOTS)).max(f64::EPSILON);
    let mut bins = vec![(0.0, 0.0, 0.0); KNOTS];
    for &(x, y, w) in points {
        let bin = usize::saturating_from(((x - low) / width).max(0.0)).min(KNOTS - 1);
        if let Some(bin) = bins.get_mut(bin) {
            *bin = (w.mul_add(x.exp2(), bin.0), w.mul_add(y, bin.1), bin.2 + w);
        }
    }
    bins
}

/// The bins' averages as knots, each level no lower than the last.
pub(super) fn knots(bins: &[(f64, f64, f64)]) -> Option<Vec<(f64, f64)>> {
    let mut highest = 0.0_f64;
    let knots: Vec<(f64, f64)> = bins
        .iter()
        .filter(|bin| bin.2 > 0.0)
        .map(|&(x, y, w)| {
            highest = highest.max(y / w);
            (x / w, highest)
        })
        .collect();
    (knots.len() >= 4).then_some(knots)
}

/// A value along a curve of knots, or back along it, straight between
/// knots and level past the ends.
pub(super) fn along(knots: &[(f64, f64)], value: f64, back: bool) -> f64 {
    let pick = |knot: &(f64, f64)| if back { (knot.1, knot.0) } else { *knot };
    let (Some(first), Some(last)) = (knots.first().map(pick), knots.last().map(pick)) else {
        return value;
    };
    if value <= first.0 {
        return first.1;
    }
    if value >= last.0 {
        return last.1;
    }
    let after = knots.iter().map(pick).position(|(x, _)| x > value).unwrap_or(knots.len() - 1);
    let (Some(before), Some(next)) = (knots.get(after.max(1) - 1), knots.get(after)) else {
        return value;
    };
    let ((x0, y0), (x1, y1)) = (pick(before), pick(next));
    if x1 - x0 <= f64::EPSILON { y1 } else { y0 + (y1 - y0) * (value - x0) / (x1 - x0) }
}
