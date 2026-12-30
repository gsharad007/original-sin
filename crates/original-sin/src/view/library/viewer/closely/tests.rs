use eframe::egui::vec2;
use sin_catalog::develop::Crop;
use sin_imaging::develop::Part;

use super::super::testing::{drawn, on_a_screen, sized, texture};
use super::pieces::PIECE;
use super::*;

const PHOTO: Vec2 = vec2(4000.0, 3000.0);

#[test]
fn what_is_drawn_is_told_in_the_dots_of_the_screen() {
    let (fitted, laid) = on_a_screen(2.0, |ui| {
        let (before, photo) = (drawn(ui), close(1.0, Pos2::ZERO));
        let (texture, recipe) = (texture(ui.ctx(), (400, 300)), Develop::default());
        let here = Here { texture: &texture, recipe: &recipe, is_whole: true };
        photo.lay_whole((here, &recipe), ui);
        (photo.drawn(ui).fitted / photo.fitted, drawn(ui) - before)
    });
    assert!((fitted - 2.0).abs() < 1e-6, "{fitted}");
    assert_eq!(laid, 1);
}

fn laid(quarters: u8) -> Closely {
    let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 100.0));
    let rotation = Rotation::quarter_turns(quarters);
    let size = picture::turned(vec2(400.0, 200.0), rotation);
    Closely { size, rect, pane: rect, rotation, fitted: 1.0, across: 200 }
}

#[test]
fn a_turned_photo_has_its_pieces_turned_with_it() {
    let corner = Rect::from_min_size(Pos2::ZERO, vec2(20.0, 20.0));
    let place = |quarters| laid(quarters).on_screen(corner);
    let rect = laid(0).rect;
    let ends = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for (quarters, end) in (0..4).zip(ends) {
        let place = place(quarters);
        let corners =
            [place.left_top(), place.right_top(), place.right_bottom(), place.left_bottom()];
        let nearest = corners.map(|corner| (corner - end).length());
        assert!(nearest[usize::from(quarters)] < 0.01, "{quarters} turns: {place:?}");
        assert!((place.size() - vec2(10.0, 10.0)).length() < 0.01, "{place:?}");
    }
}

#[test]
fn a_picture_cropped_otherwise_is_laid_where_it_belongs() {
    let half = Develop { crop: Crop::new(0.5, 0.0, 1.0, 1.0), ..Develop::default() };
    let whole = Develop::default();
    let photo = laid(0);
    let part = photo.part_in(&half, &whole);
    assert_eq!(part, Rect::from_min_max(pos2(200.0, 0.0), pos2(400.0, 200.0)));
    let part = photo.part_in(&whole, &half);
    assert_eq!(part, Rect::from_min_max(pos2(-400.0, 0.0), pos2(400.0, 200.0)));
    assert_eq!(photo.part_in(&half, &half), Rect::from_min_size(Pos2::ZERO, photo.size));
}

#[test]
fn what_is_in_view_is_found_however_the_photo_is_turned() {
    for quarters in 0..4 {
        let mut photo = laid(quarters);
        let corner = Rect::from_min_size(Pos2::ZERO, vec2(30.0, 20.0));
        photo.pane = photo.on_screen(corner);
        let seen = photo.on_photo(photo.pane);
        assert!((seen.min - corner.min).length() < 0.01, "{quarters} turns: {seen:?}");
        assert!((seen.max - corner.max).length() < 0.01, "{quarters} turns: {seen:?}");
    }
}

/// A photo with a corner of it filling the pane, at `scale`.
fn close(scale: f32, corner: Pos2) -> Closely {
    let pane = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 750.0));
    let rect = Rect::from_min_size(corner, PHOTO * scale);
    let rotation = Rotation::default();
    Closely { size: PHOTO, rect, pane, rotation, fitted: 0.25, across: 1000 }
}

fn piece(look: &Look, corner: Pos2) -> Key {
    let piece = Rect::from_min_size(corner, Vec2::splat(PIECE));
    Key::Part(look.clone(), held(piece, PHOTO))
}

#[test]
fn a_photo_looked_at_closely_asks_for_the_pieces_in_view() {
    let look = Look::of(&sized(4000, 3000));
    let asked = |scale: f32, corner: Pos2| {
        on_a_screen(1.0, |ui| {
            let gallery = Gallery::default();
            close(scale, corner).lay_pieces(&gallery, &look, ui);
            gallery.take_wanted()
        })
    };
    assert_eq!(asked(0.25, Pos2::ZERO), [], "it fits");
    assert_eq!(asked(1.0, Pos2::ZERO), [piece(&look, Pos2::ZERO)]);
    let two = [Pos2::ZERO, pos2(1024.0, 0.0)].map(|corner| piece(&look, corner));
    assert_eq!(asked(1.0, pos2(-500.0, 0.0)), two);
}

#[test]
fn what_was_drawn_while_a_slider_moved_stands_in_until_the_photo_is_here() {
    let [saved, brighter, _] = looks();
    let view = held(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 750.0)), PHOTO);
    let laid = |look: &Look, is_whole_here: bool| {
        on_a_screen(1.0, |ui| {
            let mut gallery = Gallery::default();
            gallery.insert(Key::Part(look.clone(), view), texture(ui.ctx(), view.size));
            if is_whole_here {
                gallery.insert(Key::Full(saved.clone(), 1000), texture(ui.ctx(), (1000, 750)));
            }
            let before = drawn(ui);
            close(1.0, Pos2::ZERO).lay_pieces(&gallery, &saved, ui);
            drawn(ui) - before
        })
    };
    assert_eq!([laid(&brighter, false), laid(&brighter, true)], [1, 0]);
    assert_eq!([laid(&saved, false), laid(&saved, true)], [1, 1], "it is as it was asked for");
}

/// A photo as saved, with a brighter light and with another shape.
fn looks() -> [Look; 3] {
    let saved = Look::of(&sized(4000, 3000));
    let with = |develop| Look { develop, ..saved.clone() };
    let brighter = with(Develop { exposure: 9, ..Develop::default() });
    let half = with(Develop { crop: Crop::new(0.5, 0.0, 1.0, 1.0), ..Develop::default() });
    [saved, brighter, half]
}

#[test]
fn while_a_slider_moves_what_is_in_view_is_drawn_at_its_own_size_in_time() {
    let [saved, brighter, half] = looks();
    let live = |scale: f32, look: &Look, pace: Option<u32>| {
        on_a_screen(1.0, |ui| {
            let mut gallery = Gallery::default();
            gallery.tell_pace([None, pace]);
            let laid = close(scale, Pos2::ZERO).lay_live((&gallery, Some(30)), [look, &saved], ui);
            (laid, gallery.take_wanted())
        })
    };
    let view = Part { corner: (0, 0), size: (1004, 754) };
    let wanted = vec![Key::Part(brighter.clone(), view)];
    assert_eq!(live(1.0, &brighter, None), (true, wanted.clone()));
    assert_eq!(live(1.0, &brighter, Some(30_000)), (true, wanted));
    assert_eq!(live(1.0, &brighter, Some(20_000)), (false, vec![]), "there is no time");
    assert_eq!(live(0.25, &brighter, None), (false, vec![]), "it fits");
    assert_eq!(live(1.0, &half, None), (false, vec![]), "its shape changes");
}

#[test]
fn the_newest_picture_of_what_is_in_view_stands_in_for_the_next() {
    let ctx = egui::Context::default();
    let saved = Look::of(&sized(4000, 3000));
    let with =
        |exposure| Look { develop: Develop { exposure, ..Develop::default() }, ..saved.clone() };
    let view = held(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 750.0)), PHOTO);
    let elsewhere = Part { corner: (500, 0), ..view };
    let mut gallery = Gallery::default();
    let show = |gallery: &mut Gallery, look: Look, part: Part| {
        gallery.insert(Key::Part(look, part), texture(&ctx, part.size));
    };
    for (exposure, part) in [(1, view), (2, view), (3, elsewhere)] {
        show(&mut gallery, with(exposure), part);
    }
    let found = |look: &Look| gallery.covering(look, view).map(|(key, _)| key.clone());
    assert_eq!(found(&with(4)), Some(Key::Part(with(2), view)), "the newest that has all of it");
    assert_eq!(found(&with(1)), Some(Key::Part(with(1), view)), "or the one asked for");
    show(&mut gallery, with(5), view);
    assert!(!gallery.holds(&Key::Part(with(1), view)), "few are kept of one part");
    assert!(gallery.holds(&Key::Part(with(3), elsewhere)));
}

#[test]
fn the_saved_pieces_stay_until_there_is_anything_newer_but_for_another_shape() {
    let [saved, brighter, half] = looks();
    let laid = |look: &Look| {
        on_a_screen(1.0, |ui| {
            let mut gallery = Gallery::default();
            gallery.insert(piece(&saved, Pos2::ZERO), texture(ui.ctx(), (1028, 1028)));
            let before = drawn(ui);
            close(1.0, Pos2::ZERO).lay_saved(&gallery, [look, &saved], ui);
            drawn(ui) - before
        })
    };
    assert_eq!((laid(&brighter), laid(&half)), (1, 0));
}
