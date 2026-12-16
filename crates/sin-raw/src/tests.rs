use super::*;
use fixture::{Dng, RGGB, Value};

/// A level of light as a 16-bit sample.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "light is from nought to one"
)]
fn level(light: f64) -> u16 {
    (light * 65535.0).round() as u16
}

/// A sensor seeing `colour` everywhere through an RGGB filter.
fn seeing(width: usize, height: usize, colour: impl Fn(usize, usize) -> [f64; 3]) -> Vec<u16> {
    (0..width * height)
        .map(|at| {
            let (x, y) = (at % width, at / width);
            let channel = usize::from(RGGB[y % 2 * 2 + x % 2]);
            level(colour(x, y)[channel])
        })
        .collect()
}

fn pixel(picture: &DynamicImage, x: u32, y: u32) -> [u8; 3] {
    picture.to_rgb8().get_pixel(x, y).0
}

#[test]
fn grey_as_the_camera_saw_it_develops_to_grey() {
    let neutral = [0.5, 1.0, 0.8];
    let samples = seeing(8, 6, |_, _| neutral.map(|v| v * 0.4));
    let dng = Dng::bayer(8, 6, RGGB, &samples).with(
        50728,
        Value::Rationals(vec![(1, 2), (1, 1), (4, 5)]),
        true,
    );
    let bytes = dng.bytes();
    assert!(is_dng(&bytes));
    let picture = develop(&bytes, None, || None).expect("develops");
    assert_eq!((picture.width(), picture.height()), (8, 6));
    let middle = pixel(&picture, 4, 3);
    assert!(middle[0].abs_diff(middle[1]) <= 2 && middle[2].abs_diff(middle[1]) <= 2, "{middle:?}");
    assert!((140..220).contains(&middle[1]), "{middle:?}");
}

#[test]
fn the_camera_asks_for_more_light_and_gets_it() {
    let samples = seeing(4, 4, |_, _| [0.2; 3]);
    let plain =
        develop(&Dng::bayer(4, 4, RGGB, &samples).bytes(), None, || None).expect("develops");
    let brighter =
        Dng::bayer(4, 4, RGGB, &samples).with(50730, Value::SignedRationals(vec![(1, 1)]), true);
    let brighter = develop(&brighter.bytes(), None, || None).expect("develops");
    assert!(pixel(&brighter, 1, 1)[1] > pixel(&plain, 1, 1)[1] + 20);
}

/// Bright on the left half, dark on the right.
fn halves(width: usize, height: usize) -> Dng {
    let samples = seeing(width, height, |x, _| if x < width / 2 { [0.9; 3] } else { [0.02; 3] });
    let width = u32::try_from(width).expect("small");
    Dng::bayer(width, u32::try_from(height).expect("small"), RGGB, &samples)
}

#[test]
fn the_picture_is_turned_upright_as_the_camera_says() {
    let turned = halves(8, 4).with(274, Value::Shorts(vec![6]), true);
    let picture = develop(&turned.bytes(), None, || None).expect("develops");
    assert_eq!((picture.width(), picture.height()), (4, 8));
    assert!(pixel(&picture, 2, 1)[1] > 200 && pixel(&picture, 2, 6)[1] < 60);
}

#[test]
fn the_default_crop_is_kept_and_halved_for_small_pictures() {
    let crop = halves(16, 8).with(50719, Value::Rationals(vec![(4, 1), (2, 1)]), false).with(
        50720,
        Value::Rationals(vec![(8, 1), (4, 1)]),
        false,
    );
    let whole = develop(&crop.bytes(), None, || None).expect("develops");
    assert_eq!((whole.width(), whole.height()), (8, 4));
    assert!(pixel(&whole, 1, 1)[1] > 200 && pixel(&whole, 6, 1)[1] < 60);
    let small = develop(&crop.bytes(), Some(8), || None).expect("develops");
    assert_eq!((small.width(), small.height()), (4, 2));
    assert_eq!(develop(&crop.bytes(), Some(9), || None).map(|p| p.width()), Some(8));
    let outside = halves(8, 4).with(50719, Value::Rationals(vec![(20, 1), (0, 1)]), false).with(
        50720,
        Value::Rationals(vec![(8, 1), (4, 1)]),
        false,
    );
    assert_eq!(develop(&outside.bytes(), None, || None).map(|p| p.width()), Some(8));
}

#[test]
fn the_daylight_matrix_is_chosen_over_another() {
    // WHY: under tungsten this camera would see red as blue
    let swapped = vec![(0, 1), (0, 1), (1, 1), (0, 1), (1, 1), (0, 1), (1, 1), (0, 1), (0, 1)];
    let red = seeing(4, 4, |_, _| [0.5, 0.05, 0.05]);
    let dng =
        Dng::bayer(4, 4, RGGB, &red).with(50722, Value::SignedRationals(swapped.clone()), true);
    let tungsten_first = dng.with(50779, Value::Shorts(vec![17]), true);
    let colour = pixel(&develop(&tungsten_first.bytes(), None, || None).expect("develops"), 1, 1);
    assert!(colour[0] > colour[2] + 100, "{colour:?}");
    let only_tungsten = Dng::bayer(4, 4, RGGB, &red)
        .with(50721, Value::SignedRationals(swapped), true)
        .with(50778, Value::Shorts(vec![17]), true);
    let colour = pixel(&develop(&only_tungsten.bytes(), None, || None).expect("develops"), 1, 1);
    assert!(colour[2] > colour[0] + 100, "{colour:?}");
}

#[test]
fn a_linear_raw_is_never_halved() {
    let dng = Dng::bayer(4, 2, RGGB, &[30_000; 24])
        .with(262, Value::Shorts(vec![34892]), false)
        .with(277, Value::Shorts(vec![3]), false);
    let picture = develop(&dng.bytes(), Some(1), || None).expect("develops");
    assert_eq!((picture.width(), picture.height()), (4, 2));
}

#[test]
fn what_is_not_a_developable_dng_is_refused() {
    let good = Dng::bayer(2, 2, RGGB, &[0; 4]);
    let mut not_dng = good.clone();
    not_dng.main.push((50706, Value::Other(99, 1, vec![0; 4])));
    let no_matrix = Dng { main: vec![], ..good.clone() };
    let no_sensor = good.clone().with(262, Value::Shorts(vec![2]), false);
    let unread = good.with(259, Value::Shorts(vec![34713]), false);
    for dng in [not_dng, no_matrix, no_sensor, unread] {
        assert!(develop(&dng.bytes(), None, || None).is_none(), "{dng:?}");
    }
    assert!(!is_dng(b"\xFF\xD8\xFF\xE0 a jpeg") && develop(b"II*\0", None, || None).is_none());
}

/// Made-up sensor data written by PiDNG, stored as it is and as lossless
/// JPEG: a red patch, grey and a blue patch, brighter towards the bottom.
/// LibRaw develops both to red (151, 54, 44), grey (160, 160, 161) and blue
/// (39, 65, 152) across the middle row.
const PIDNG: [&[u8]; 2] = [
    include_bytes!("../fixtures/pidng-plain.dng"),
    include_bytes!("../fixtures/pidng-lossless.dng"),
];

#[test]
fn dngs_from_another_writer_develop_to_the_colours_libraw_gives() {
    let [plain, lossless] =
        PIDNG.map(|bytes| develop(bytes, None, || None).expect("develops").to_rgb8());
    assert_eq!(plain, lossless);
    assert_eq!(plain.dimensions(), (64, 48));
    let [red, grey, blue] = [5, 32, 58].map(|x| plain.get_pixel(x, 24).0);
    assert!(red[0] > red[1] + 80 && red[1].abs_diff(red[2]) < 20, "{red:?}");
    assert!(grey[0].abs_diff(grey[1]) <= 3 && grey[2].abs_diff(grey[1]) <= 3, "{grey:?}");
    assert!((140..190).contains(&grey[1]), "{grey:?}");
    assert!(blue[2] > blue[1] + 70 && blue[1] > blue[0], "{blue:?}");
}
