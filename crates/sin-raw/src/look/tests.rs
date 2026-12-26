use super::*;

/// A picture taller than wide, its top left pixel white.
fn upright() -> Look {
    let picture =
        RgbImage::from_fn(2, 3, |x, y| image::Rgb([if (x, y) == (0, 0) { 255 } else { 0 }; 3]));
    Look { picture, size: (200, 300) }
}

/// The size the picture has on a sensor wider than tall, and where its top
/// left pixel then lies.
fn laid(orientation: Orientation) -> ((u32, u32), (u32, u32)) {
    let look = upright().laid((600, 400), Some(orientation));
    let white = look.picture.enumerate_pixels().find(|(_, _, pixel)| pixel[0] == 255);
    (look.size, white.map(|(x, y, _)| (x, y)).expect("a white pixel"))
}

#[test]
fn a_jpeg_the_camera_turned_upright_is_turned_back() {
    assert_eq!(laid(Orientation::Rotate90), ((300, 200), (0, 1)));
    assert_eq!(laid(Orientation::Rotate270), ((300, 200), (2, 0)));
}

#[test]
fn a_jpeg_that_lies_as_the_sensor_does_is_left_alone() {
    let same = upright().laid((400, 600), Some(Orientation::Rotate90));
    assert_eq!((same.size, same.picture.dimensions()), ((200, 300), (2, 3)));
    assert_eq!(laid(Orientation::NoTransforms).0, (200, 300), "nothing says how to turn it");
}
