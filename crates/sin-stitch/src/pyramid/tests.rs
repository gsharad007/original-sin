use super::*;

/// Values with no pattern to them.
fn speckled(width: u32, height: u32) -> Plane {
    let mut state = 7_u32;
    let mut plane = Plane::zero(width, height);
    for value in &mut plane.values {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *value = f32::from(state.to_be_bytes()[0]) / 255.0;
    }
    plane
}

/// A plane worked out one value at a time.
fn one_by_one(width: u32, height: u32, value: impl Fn(i64, i64) -> f32) -> Plane {
    let places = (0..i64::from(height)).flat_map(|y| (0..i64::from(width)).map(move |x| (x, y)));
    Plane { width, height, values: places.map(|(x, y)| value(x, y)).collect() }
}

/// Five values around the one at `at`, weighed.
fn around_one(at: i64, value: impl Fn(i64) -> f32) -> f32 {
    BLUR.iter().zip(-2..).map(|(weight, step)| weight * value(at + step)).sum()
}

/// The value at `at` on a line twice as long as the one `value` reads.
fn between(at: i64, value: impl Fn(i64) -> f32) -> f32 {
    let half = at.div_euclid(2);
    if at % 2 == 0 {
        6.0_f32.mul_add(value(half), value(half - 1) + value(half + 1)) / 8.0
    } else {
        f32::midpoint(value(half), value(half + 1))
    }
}

fn near(found: &Plane, expected: &Plane, what: &str) {
    assert_eq!((found.width, found.height), (expected.width, expected.height), "{what}");
    assert_eq!(found.values.len(), expected.values.len(), "{what}");
    let furthest = found.values.iter().zip(&expected.values).map(|(a, b)| (a - b).abs());
    let furthest = furthest.fold(0.0, f32::max);
    assert!(furthest < 1e-5, "{what} is {furthest} off");
}

#[test]
fn whole_lines_come_out_as_value_by_value() {
    assert_eq!(weighed([0.0, 0.0, 1.0, 0.0, 0.0]), 0.375);
    for (width, height) in [(1, 1), (2, 3), (3, 2), (4, 5), (5, 4), (13, 9), (16, 7), (33, 6)] {
        let plane = speckled(width, height);
        let named = |what: &str| format!("{width} by {height} {what}");
        let across = one_by_one(width, height, |x, y| around_one(x, |x| plane.at(x, y)));
        let blurred = one_by_one(width, height, |x, y| around_one(y, |y| across.at(x, y)));
        near(&plane.blurred(), &blurred, &named("blurred"));
        let (half_w, half_h) = (width.div_ceil(2), height.div_ceil(2));
        let reduced = one_by_one(half_w, half_h, |x, y| blurred.at(2 * x, 2 * y));
        near(&plane.reduced(), &reduced, &named("reduced"));
        for (to_w, to_h) in [(2 * width, 2 * height), (2 * width - 1, 2 * height - 1)] {
            let across = one_by_one(to_w, height, |x, y| between(x, |x| plane.at(x, y)));
            let expanded = one_by_one(to_w, to_h, |x, y| between(y, |y| across.at(x, y)));
            near(&plane.expanded(to_w, to_h), &expanded, &named("expanded"));
        }
    }
}

#[test]
fn a_picture_blended_with_nothing_else_is_as_it_was() {
    let size = (24, 17);
    let level = |x: u32, y: u32, c: u32| u16::try_from(x * 1500 + y * 700 + c * 90).expect("low");
    let picture = Deep::from_fn(32, 20, |x, y| image::Rgb([0, 1, 2].map(|c| level(x, y, c))));
    let own = channels(&picture, (3, 2), size);
    for (c, plane) in (0..).zip(&own) {
        let expected = one_by_one(size.0, size.1, |x, y| {
            let [x, y] = [x, y].map(|at| u32::try_from(at).expect("low"));
            f32::from(level(x + 3, y + 2, c)) / f32::from(u16::MAX)
        });
        near(plane, &expected, "a channel");
    }
    let mut blend = Blend::new(size.0, size.1, depth(size.0, size.1));
    assert_eq!(blend.scales(), 3);
    blend.add(own, Plane::filled(size.0, size.1, 0.5), (0, 0));
    let blended = blend.finish();
    assert_eq!(blended.dimensions(), size);
    for (x, y, pixel) in blended.enumerate_pixels() {
        let wanted = [0, 1, 2].map(|c| level(x + 3, y + 2, c));
        let is_near = pixel.0.iter().zip(wanted).all(|(&found, wanted)| found.abs_diff(wanted) < 2);
        assert!(is_near, "{pixel:?}, not {wanted:?}, at {x} {y}");
    }
}

#[test]
fn values_are_added_where_they_lie_and_only_there() {
    let mut sum = Plane::filled(4, 3, 1.0);
    let values = Plane { width: 3, height: 2, values: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0] };
    sum.add_at((2, 1), &values, None);
    assert_eq!(sum.values, [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 3.0, 1.0, 1.0, 5.0, 6.0]);
    let halves = Plane { values: vec![0.5, 0.5, 0.5, 0.0, 2.0, 0.5], ..values.clone() };
    sum.add_at((0, 2), &values, Some(&halves));
    assert_eq!(sum.values[8..], [1.5, 2.0, 6.5, 6.0]);
    sum.add_at((9, 0), &values, None);
    sum.add_at((0, 9), &values, None);
    assert_eq!(sum.values[..8], [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 3.0]);
}

#[test]
fn a_value_that_nothing_weighs_is_nought() {
    let plane = |values: [f32; 3]| Plane { width: 3, height: 1, values: values.to_vec() };
    let found = plane([1.0, 2.0, 3.0]).divided(&plane([2.0, 0.0, 0.5]));
    assert_eq!(found, plane([0.5, 0.0, 6.0]));
}
