use super::*;
use crate::develop::camera::Row as _;

/// A tile whose colours say where on the picture each pixel is.
fn chart(part: Part, whole: (u32, u32)) -> Tile {
    Tile::filled((part, whole), true, |y, row| {
        let levels = (part.corner.0..part.corner.0 + part.size.0)
            .map(|x| [x, y, x / 256 + y, x + y].map(|value| f32::nearest_from(value % 256)));
        row.put(levels);
    })
}

#[test]
fn a_picture_put_together_from_tiles_is_the_picture() {
    let whole = (1100, 600);
    let one = ImageBuffer::<Rgba<u8>, _>::from_fn(whole.0, whole.1, |x, y| {
        Rgba([x, y, x / 256 + y, x + y].map(|level| u8::try_from(level % 256).expect("low")))
    });
    let all = assembled::<u8>(Part::all(whole), |part| chart(part, whole));
    assert_eq!(all, one);
    let part = Part { corner: (301, 77), size: (600, 300) };
    let cut = image::imageops::crop_imm(&one, 301, 77, 600, 300).to_image();
    for margin in [0, 5] {
        let some = assembled::<u8>(part, |part| chart(part.grown(margin, whole), whole));
        assert_eq!(some, cut, "with {margin} round each tile");
    }
    let none = assembled::<u8>(Part { corner: (0, 0), size: (0, 9) }, |part| chart(part, whole));
    assert_eq!(none.dimensions(), (0, 9));
}

#[test]
fn parts_stay_on_the_picture_and_begin_on_even_pixels() {
    let part = Part { corner: (7, 90), size: (20, 30) };
    assert_eq!(part.within((100, 100)), Part { corner: (7, 90), size: (20, 10) });
    assert_eq!(part.within((5, 5)), Part { corner: (5, 5), size: (0, 0) });
    assert_eq!(part.grown(2, (100, 125)), Part { corner: (4, 88), size: (26, 34) });
    assert_eq!(part.grown(50, (101, 101)), Part { corner: (0, 40), size: (78, 61) });
}

#[test]
fn every_pixel_of_a_row_is_changed_whatever_its_length() {
    for width in [1, 15, 16, 17, 40] {
        let part = Part { corner: (3, 2), size: (width, 2) };
        let mut tile = chart(part, (100, 100));
        tile.each(|(x, y), [red, green, _]| [red + 1.0, green, x * y]);
        for (row, y) in tile.rows().zip([2.0_f32, 3.0]) {
            for (at, x) in (3..3 + width).map(f32::nearest_from).enumerate() {
                let colour = [row[0][at], row[1][at], row[2][at]];
                assert_eq!(colour, [x + 1.0, y, (x + 0.5) * (y + 0.5)], "{at} of {width}");
            }
        }
    }
}

#[test]
fn a_part_holds_what_lies_inside_it_or_is_the_same() {
    let part = |corner, size| Part { corner, size };
    let here = part((10, 20), (30, 40));
    assert!(here.holds(here) && here.holds(part((11, 21), (29, 39))));
    for other in [
        part((9, 20), (30, 40)),
        part((10, 19), (30, 40)),
        part((11, 20), (30, 40)),
        part((10, 21), (30, 40)),
    ] {
        assert!(!here.holds(other), "{other:?}");
    }
}
