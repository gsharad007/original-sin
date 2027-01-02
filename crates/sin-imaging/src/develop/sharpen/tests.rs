use super::*;

#[test]
fn the_blur_spreads_a_dot_evenly_and_keeps_flat_areas() {
    let mut plane = vec![100.0; 81];
    plane[4 * 9 + 4] = 255.0;
    let blurred = soft(plane, 9);
    let at = |x: usize, y: usize| blurred[y * 9 + x];
    assert!(at(4, 4) < 255.0 && at(4, 4) > at(5, 4) && at(5, 4) > at(6, 4));
    assert_eq!([at(3, 4), at(4, 3), at(4, 5)], [at(5, 4); 3], "even");
    assert!((at(0, 0) - 100.0).abs() < 1e-3, "flat");
    let light: f32 = blurred.iter().sum();
    assert!((light - 8255.0).abs() < 0.1, "no light lost: {light}");
    assert_eq!(soft(Vec::new(), 1), Vec::<f32>::new());
    assert!((soft(vec![7.0], 1)[0] - 7.0).abs() < 1e-5, "one pixel blurs to itself");
}
