use super::*;
use crate::filter::Pattern;
use crate::filter::tests::XTRANS;

#[test]
fn places_near_an_edge_are_told_from_those_inside() {
    assert_eq!([3, 4, 5, 6].map(|at| is_inside(at, 10)), [false, true, true, false]);
}

fn is_near(found: f32, expected: f32) -> bool {
    (found - expected).abs() < 1e-5 * expected.abs().max(1.0)
}

#[test]
fn green_is_nearer_the_nearer_of_two_and_changes_evenly_between_them() {
    let pair = Pair { before: (0.2, steps(1)), after: (0.8, steps(2)) };
    assert!(is_near(pair.middle(), 0.4) && is_near(pair.slope(), 0.2));
}

#[test]
fn a_way_counts_less_the_more_green_changes_along_it() {
    let least = EDGE / 8.0;
    let found = [0.0, least, 3.0 * least].map(|change| weight(change) * least * least);
    assert!(found.iter().zip([1.0, 0.25, 0.0625]).all(|(&a, b)| is_near(a, b)), "{found:?}");
}

#[test]
fn there_is_no_light_outside_the_sensor_but_greens_around_every_place() {
    let pattern = Pattern::XTrans(XTRANS);
    let mosaic = Mosaic { width: 6, height: 6, pattern, light: vec![0.5; 36] };
    let places = [(5, 5), (6, 0), (0, 6), (-1, 3), (3, -1)];
    assert_eq!(places.map(|at| seen(&mosaic, at)), [Some(0.5), None, None, None, None]);
    assert!((0..36).all(|at| greens(&mosaic, (at % 6, at / 6)).is_some()));
}

#[test]
fn green_from_places_known_beforehand_is_as_when_they_are_looked_for() {
    let (width, height) = (31, 26);
    let light =
        (0..width * height).map(|at| steps(isize::try_from(at * 37 % 101).unwrap_or(0)) / 101.0);
    let pattern = Pattern::XTrans(XTRANS);
    let mosaic = Mosaic { width, height, pattern, light: light.collect() };
    let filled = Green::of(&mosaic);
    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
        let seen = mosaic.colour(x, y) == 1;
        let wanted = if seen { mosaic.line(y)[x] } else { green(&mosaic, (x, y)) };
        assert_eq!(filled.at(x, y), wanted, "{x} {y}");
    }
}
