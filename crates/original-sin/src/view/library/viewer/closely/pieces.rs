//! The pieces a photo is drawn in at its own size.

use eframe::egui::{Pos2, Rect, Vec2, vec2};
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_imaging::develop::Part;

/// How many pixels long each side of a piece of a photo is.
pub(super) const PIECE: f32 = 1024.0;
/// How many pixels round it are drawn with each piece, so that no seam shows.
const MARGIN: Vec2 = Vec2::splat(4.0);

/// The pixels of a photo of this size drawn to show a piece of it: some of
/// those round it too.
pub(super) fn held(piece: Rect, size: Vec2) -> Part {
    let whole = |at: Vec2| (u32::saturating_from(at.x), u32::saturating_from(at.y));
    let from = whole((piece.min.to_vec2() - MARGIN).floor().max(Vec2::ZERO));
    let to = whole((piece.max.to_vec2() + MARGIN).ceil().min(size));
    Part { corner: from, size: (to.0.saturating_sub(from.0), to.1.saturating_sub(from.1)) }
}

/// The share of a picture of `part` of a photo that shows a piece of it.
pub(super) fn share(piece: Rect, part: Part) -> Rect {
    let size = |(x, y): (u32, u32)| vec2(f32::nearest_from(x), f32::nearest_from(y));
    let (from, whole) = (size(part.corner), size(part.size));
    let place = |at: Pos2| ((at.to_vec2() - from) / whole).to_pos2();
    Rect::from_min_max(place(piece.min), place(piece.max))
}

/// The pieces a photo of this size is cut in.
pub(super) fn pieces(size: Vec2) -> impl Iterator<Item = Rect> {
    let counts = (size / PIECE).ceil();
    let [columns, rows] = [counts.x, counts.y].map(u32::saturating_from);
    let all = (0..rows).flat_map(move |row| (0..columns).map(move |column| (column, row)));
    all.map(move |(column, row)| {
        let from = vec2(f32::nearest_from(column), f32::nearest_from(row)) * PIECE;
        let square = Rect::from_min_size(from.to_pos2(), Vec2::splat(PIECE));
        square.intersect(Rect::from_min_size(Pos2::ZERO, size))
    })
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    #[test]
    fn the_pieces_cover_the_photo_once() {
        let found: Vec<Rect> = pieces(vec2(2500.0, 1024.0)).collect();
        let across: Vec<_> = found.iter().map(|piece| (piece.min.x, piece.width())).collect();
        assert_eq!(across, [(0.0, 1024.0), (1024.0, 1024.0), (2048.0, 452.0)]);
    }

    #[test]
    fn a_piece_shows_none_of_what_is_round_it() {
        let piece = Rect::from_min_size(pos2(1024.0, 0.0), vec2(1024.0, 1024.0));
        let part = held(piece, vec2(4000.0, 3000.0));
        assert_eq!((part.corner, part.size), ((1020, 0), (1032, 1028)));
        let seen = share(piece, part);
        assert!(seen.min.x.mul_add(1032.0, -4.0).abs() < 0.01 && seen.min.y == 0.0, "{seen:?}");
        assert!(seen.max.x.mul_add(1032.0, -1028.0).abs() < 0.01, "{seen:?}");
        assert!(seen.max.y.mul_add(1028.0, -1024.0).abs() < 0.01, "{seen:?}");
    }
}
