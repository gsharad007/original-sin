use eframe::egui::pos2;
use sin_catalog::develop::Crop;

use super::*;
use crate::app::library::testing;
use crate::view::library::viewer::testing::{on_a_screen, run, sized, texture};

#[test]
fn a_photo_is_as_big_as_its_file_says_held_as_its_picture_shows() {
    let ctx = egui::Context::default();
    let (upright, wide) = (texture(&ctx, (192, 256)), texture(&ctx, (128, 64)));
    let plain = Develop::default();
    let entry = sized(4000, 3000);
    let here = |texture, recipe| Some(Here { texture, recipe, is_whole: false });
    assert_eq!(full_size(&entry, &plain, None), vec2(4000.0, 3000.0));
    assert_eq!(full_size(&entry, &plain, here(&upright, &plain)), vec2(3000.0, 4000.0));
    let strip = Develop { crop: Crop::new(0.0, 0.0, 1.0, 0.25), ..Develop::default() };
    let size = full_size(&entry, &strip, here(&upright, &plain));
    assert_eq!(size, vec2(3000.0, 1000.0));
    let cut = texture(&ctx, (300, 100));
    let size = full_size(&entry, &plain, here(&cut, &strip));
    assert_eq!(size, vec2(3000.0, 4000.0), "a wide crop of an upright photo");
    let unknown = testing::entry("a.jpg", "2024:03:01 10:00:00");
    assert_eq!(full_size(&unknown, &plain, here(&wide, &plain)), vec2(2560.0, 1280.0));
    let whole = Some(Here { texture: &wide, recipe: &plain, is_whole: true });
    assert_eq!(full_size(&unknown, &plain, whole), vec2(128.0, 64.0));
}

#[test]
fn only_a_picture_held_the_other_way_turns_a_photo() {
    let ctx = egui::Context::default();
    let plain = Develop::default();
    let size = |(width, height), picture| {
        let texture = &texture(&ctx, picture);
        let here = Here { texture, recipe: &plain, is_whole: false };
        let size = full_size(&sized(width, height), &plain, Some(here));
        (size.x, size.y)
    };
    assert_eq!(size((3000, 4000), (192, 256)), (3000.0, 4000.0));
    assert_eq!(size((3000, 4000), (256, 192)), (4000.0, 3000.0));
    assert_eq!(size((3999, 4000), (256, 256)), (3999.0, 4000.0), "all but square");
    assert_eq!(size((4000, 3999), (256, 256)), (4000.0, 3999.0));
}

#[test]
fn a_photo_is_drawn_with_a_pixel_for_each_of_the_screens() {
    let side = |entry: Entry, scales| {
        let size = full_size(&entry, &Develop::default(), None);
        across(&entry, size, scales)
    };
    assert_eq!(side(sized(4000, 3000), (0.25, 0.25)), 1000);
    assert_eq!(side(sized(4000, 3000), (0.5, 0.5)), 2000);
    assert_eq!(side(sized(4000, 3000), (2.0, 0.25)), 1000, "its pieces do the rest");
    assert_eq!(side(sized(400, 300), (1.0, 1.0)), 400, "no more than there are");
    assert_eq!(side(sized(12_000, 9000), (1.0, 0.1)), LARGEST_SIDE);
    let unknown = testing::entry("a.jpg", "2024:03:01 10:00:00");
    assert_eq!(side(unknown, (0.1, 0.1)), UNKNOWN_SIDE);
}

#[test]
fn a_photo_starts_on_one_of_the_screens_pixels_and_ends_on_one() {
    let rect = Rect::from_min_size(pos2(10.3, 20.4), vec2(100.2, 50.1));
    let laid = on_a_screen(2.0, |ui| snapped(aligned(rect, ui), vec2(200.0, 100.0), ui));
    assert_eq!(laid, Rect::from_min_size(pos2(10.5, 20.5), vec2(100.0, 50.0)));
    let far = on_a_screen(2.0, |ui| snapped(rect, vec2(150.0, 75.0), ui));
    assert_eq!(far, rect, "one that is smaller is enlarged");
}

#[test]
fn edits_are_settled_once_they_rest() {
    let mut library = testing::library(&["a.jpg"]);
    let entry = library.catalog.entries()[0].clone();
    let edits = Develop { exposure: 10, ..Develop::default() };
    let ctx = egui::Context::default();
    let settled = |library: &Library, time| {
        let mut is_it = false;
        run(&ctx, time, |ui| is_it = is_settled(library, (&entry, &edits), ui));
        is_it
    };
    assert!(settled(&library, 1.0), "saved");
    library.retouch.draft = Some(edits.clone());
    assert!(!settled(&library, 2.0) && !settled(&library, 2.1));
    assert!(settled(&library, 2.2));
}

#[test]
fn a_photo_is_too_large_only_past_the_most_pixels() {
    assert!(!is_too_large(vec2(8000.0, 8000.0)));
    assert!(is_too_large(vec2(8000.0, 8001.0)));
}
