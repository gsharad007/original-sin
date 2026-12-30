use sin_imaging::picture::{LARGE_THUMB_SIDE, THUMB_SIDE};

use super::*;
use crate::app::library::testing::opened;
use crate::view::library::viewer::testing::{drawn, on_a_screen, sized};

/// The sides of the thumbnails asked for to draw a photo this big in a
/// square of 160 points on a screen of `dots` pixels a point, showing all
/// of it if `whole`.
fn asked(size: (u32, u32), dots: f32, whole: bool) -> Vec<u32> {
    let mut library = opened(vec![sized(size.0, size.1)]);
    library.looks.whole = whole;
    on_a_screen(dots, |ui| {
        let (gallery, before) = (Gallery::default(), drawn(ui));
        let square = Rect::from_min_size(egui::Pos2::ZERO, vec2(160.0, 160.0));
        let scene = Scene { library: &library, gallery: &gallery, ui };
        scene.thumbnail(&library.catalog.entries()[0], square);
        assert!(drawn(ui) > before, "something is there until it comes");
        let sides = gallery.take_wanted().into_iter().filter_map(|key| match key {
            Key::Thumb(_, across) => Some(across),
            _ => None,
        });
        sides.collect::<Vec<u32>>()
    })
}

#[test]
fn a_thumbnail_is_as_sharp_as_its_square_on_any_screen() {
    let small = vec![THUMB_SIDE];
    let is_large = |sides: Vec<u32>| sides.contains(&LARGE_THUMB_SIDE);
    assert_eq!(asked((3000, 3000), 1.0, false), small);
    assert!(is_large(asked((3000, 3000), 2.0, false)), "on a fine screen");
    assert!(is_large(asked((4000, 2000), 1.0, false)), "its long side is cut off");
    assert!(is_large(asked((2000, 4000), 1.0, false)));
    assert_eq!(asked((4000, 2000), 1.0, true), small, "all of it is in the square");
}
