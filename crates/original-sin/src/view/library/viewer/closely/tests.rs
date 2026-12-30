use sin_catalog::develop::Crop;

use super::super::sharp::tests::{on_a_screen, sized};
use super::*;

#[test]
fn the_pieces_cover_the_photo_once() {
    let pieces: Vec<_> = parts(vec2(2500.0, 1024.0)).collect();
    assert_eq!(pieces.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [(0, 0), (1, 0), (2, 0)]);
    let widths: Vec<f32> = pieces.iter().map(|(_, part)| part.width()).collect();
    assert_eq!(widths, [1024.0, 1024.0, 452.0]);
}

#[test]
fn a_piece_shows_none_of_what_is_round_it() {
    let part = Rect::from_min_size(pos2(1024.0, 0.0), vec2(1024.0, 1024.0));
    let seen = within_margins(part, vec2(1032.0, 1028.0));
    assert!(seen.min.x.mul_add(1032.0, -4.0).abs() < 0.01 && seen.min.y == 0.0, "{seen:?}");
    assert!(seen.max.x.mul_add(1032.0, -1028.0).abs() < 0.01, "{seen:?}");
    assert!(seen.max.y.mul_add(1028.0, -1024.0).abs() < 0.01, "{seen:?}");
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
fn a_photo_looked_at_closely_asks_for_the_pieces_in_view() {
    let entry = sized(4000, 3000);
    let look = Look::of(&entry);
    let asked = |scale: f32, corner: Pos2| {
        on_a_screen(1.0, |ui| {
            let gallery = Gallery::default();
            let pane = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 750.0));
            let size = vec2(4000.0, 3000.0);
            let rect = Rect::from_min_size(corner, size * scale);
            let rotation = Rotation::default();
            let photo = Closely { size, rect, pane, rotation, fitted: 0.25, across: 1000 };
            photo.lay_pieces(&gallery, &look, ui);
            gallery.take_wanted()
        })
    };
    assert_eq!(asked(0.25, Pos2::ZERO), [], "it fits");
    assert_eq!(asked(1.0, Pos2::ZERO), [Key::Part(look.clone(), (0, 0))]);
    let two = asked(1.0, pos2(-500.0, 0.0));
    assert_eq!(two, [0, 1].map(|column| Key::Part(look.clone(), (column, 0))));
}
