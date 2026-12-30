use super::{CELL, peak};
use crate::pyramid::Plane;

/// The peak found in the first cell of a dark square holding `lights`,
/// where only the first of them may be chosen.
fn found(lights: &[((u32, u32), f32)]) -> Option<f32> {
    let side = u32::try_from(CELL).unwrap() * 2;
    let index = |(x, y): (u32, u32)| usize::try_from(y * side + x).unwrap();
    let dark = vec![0.0; index((0, side))];
    let mut plane = Plane { width: side, height: side, values: dark };
    for &(at, value) in lights {
        plane.values[index(at)] = value;
    }
    let mut usable = vec![false; plane.values.len()];
    usable[index(lights[0].0)] = true;
    peak(&plane, &usable, (0, 0)).map(|(value, _)| value)
}

#[test]
fn a_peak_is_brighter_than_all_eight_pixels_around_it() {
    let middle = ((4, 4), 2.0);
    assert_eq!(found(&[middle]), Some(2.0));
    for near in [(3, 3), (4, 3), (5, 3), (3, 4), (5, 4), (3, 5), (4, 5), (5, 5)] {
        assert_eq!(found(&[middle, (near, 2.0)]), None, "as bright at {near:?}");
        assert_eq!(found(&[middle, (near, 3.0)]), None, "brighter at {near:?}");
    }
    assert_eq!(found(&[middle, ((6, 4), 3.0)]), Some(2.0));
}
