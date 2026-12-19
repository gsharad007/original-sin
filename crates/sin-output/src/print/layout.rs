//! Where photos go on a page, in tenths of a millimetre from its top left.

use super::{Layout, Paper};

/// Kept clear around the edge, where most printers cannot print: 6 mm.
const MARGIN: u32 = 60;
/// Between photos, to cut along: 4 mm.
const GAP: u32 = 40;

/// A space on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// Its left edge, in tenths of a millimetre.
    pub x: u32,
    /// Its top edge, in tenths of a millimetre.
    pub y: u32,
    /// Its width, in tenths of a millimetre.
    pub width: u32,
    /// Its height, in tenths of a millimetre.
    pub height: u32,
}

/// How a photo goes in its space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// Turned a quarter, so a wide photo fills a tall space.
    pub turn: bool,
    /// The part of the turned photo kept, in its pixels: left, top, width
    /// and height. Only when filling.
    pub crop: Option<(u32, u32, u32, u32)>,
    /// Where it lands.
    pub area: Area,
}

/// The spaces on every page, row by row.
#[must_use]
pub fn cells(paper: Paper, layout: Layout) -> Vec<Area> {
    let room = (paper.width.saturating_sub(2 * MARGIN), paper.height.saturating_sub(2 * MARGIN));
    let (across, down, width, height) = shape(room, layout);
    let left = (paper.width - span(across, width)) / 2;
    let top = (paper.height - span(down, height)) / 2;
    let step = |at: u32, size: u32, start: u32| start + at * (size + GAP);
    let row = move |row: u32| {
        (0..across).map(move |column| Area {
            x: step(column, width, left),
            y: step(row, height, top),
            width,
            height,
        })
    };
    (0..down).flat_map(row).collect()
}

/// How many spaces go across and down, and each one's size.
fn shape(room: (u32, u32), layout: Layout) -> (u32, u32, u32, u32) {
    match layout {
        Layout::Grid { across, down } => {
            let (across, down) = (across.max(1), down.max(1));
            (across, down, share(room.0, across), share(room.1, down))
        }
        Layout::Size { width, height } => sized(room, (width.max(1), height.max(1))),
    }
}

const fn share(room: u32, count: u32) -> u32 {
    room.saturating_sub(GAP * (count - 1)) / count
}

const fn span(count: u32, size: u32) -> u32 {
    count * size + (count - 1) * GAP
}

/// Prints of one size: upright or sideways, whichever fits more, or one
/// shrunk to fit when the size is larger than the paper.
fn sized(room: (u32, u32), (width, height): (u32, u32)) -> (u32, u32, u32, u32) {
    let fits = |w: u32, h: u32| ((room.0 + GAP) / (w + GAP), (room.1 + GAP) / (h + GAP));
    let (upright, sideways) = (fits(width, height), fits(height, width));
    if sideways.0 * sideways.1 > upright.0 * upright.1 {
        return (sideways.0, sideways.1, height, width);
    }
    if upright.0 * upright.1 > 0 {
        return (upright.0, upright.1, width, height);
    }
    let scale = |w: u32, h: u32| (room.0 * 1000 / w).min(room.1 * 1000 / h);
    let (w, h) =
        if scale(height, width) > scale(width, height) { (height, width) } else { (width, height) };
    let kept = scale(w, h);
    (1, 1, w * kept / 1000, h * kept / 1000)
}

/// Turns a photo of `pixels` to suit `space`, then shows it whole and
/// centred, or crops it to fill the space.
#[must_use]
pub fn fit(pixels: (u32, u32), space: Area, fill: bool) -> Fit {
    let wide = |w: u32, h: u32| w > h;
    let turn = pixels.0 != pixels.1
        && space.width != space.height
        && wide(pixels.0, pixels.1) != wide(space.width, space.height);
    let (w, h) = if turn { (pixels.1, pixels.0) } else { pixels };
    let photo = (u64::from(w.max(1)), u64::from(h.max(1)));
    if fill {
        Fit { turn, crop: Some(cropped(photo, space)), area: space }
    } else {
        Fit { turn, crop: None, area: whole(photo, space) }
    }
}

/// The middle of the photo with the space's shape.
fn cropped((w, h): (u64, u64), space: Area) -> (u32, u32, u32, u32) {
    let (sw, sh) = (u64::from(space.width), u64::from(space.height));
    let (x, y, w, h) = if w * sh > h * sw {
        let kept = h * sw / sh;
        ((w - kept) / 2, 0, kept, h)
    } else {
        let kept = w * sh / sw;
        (0, (h - kept) / 2, w, kept)
    };
    (narrow(x), narrow(y), narrow(w), narrow(h))
}

/// The largest area of the photo's shape in the space, centred.
fn whole((w, h): (u64, u64), space: Area) -> Area {
    let (sw, sh) = (u64::from(space.width), u64::from(space.height));
    let (width, height) = if w * sh > h * sw { (sw, sw * h / w) } else { (sh * w / h, sh) };
    let (width, height) = (narrow(width), narrow(height));
    let x = space.x + (space.width - width) / 2;
    let y = space.y + (space.height - height) / 2;
    Area { x, y, width, height }
}

fn narrow(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Pixels across `tenths` of a millimetre printed at 300 dots an inch.
#[must_use]
pub fn dots(tenths: u32) -> u32 {
    narrow(u64::from(tenths) * 300 / 254)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Layout = Layout::Grid { across: 1, down: 1 };
    const POSTCARD: Layout = Layout::Size { width: 1016, height: 1524 };

    fn inside(paper: Paper, area: Area) -> bool {
        area.x >= MARGIN
            && area.y >= MARGIN
            && area.x + area.width <= paper.width - MARGIN
            && area.y + area.height <= paper.height - MARGIN
    }

    #[test]
    fn a_full_page_fills_the_paper_inside_its_margins() {
        let cells = cells(Paper::A4, FULL);
        assert_eq!(cells, [Area { x: 60, y: 60, width: 1980, height: 2850 }]);
    }

    #[test]
    fn grids_share_the_page_row_by_row() {
        let cells = cells(Paper::LETTER, Layout::Grid { across: 2, down: 2 });
        assert_eq!(cells.len(), 4);
        assert!(cells.iter().all(|&area| inside(Paper::LETTER, area)));
        assert_eq!((cells[0].y, cells[1].y), (cells[0].y, cells[0].y));
        assert_eq!(cells[1].x, cells[0].x + cells[0].width + GAP);
        assert_eq!(cells[2].y, cells[0].y + cells[0].height + GAP);
        let none = cells_of(Layout::Grid { across: 0, down: 0 });
        assert_eq!(none, 1);
    }

    fn cells_of(layout: Layout) -> usize {
        cells(Paper::A4, layout).len()
    }

    #[test]
    fn print_sizes_are_kept_and_turned_to_fit_more() {
        let postcards = cells(Paper::A4, POSTCARD);
        assert_eq!(postcards.len(), 2);
        assert_eq!((postcards[0].width, postcards[0].height), (1524, 1016));
        assert!(postcards.iter().all(|&area| inside(Paper::A4, area)));
        let wallets = cells(Paper::LETTER, Layout::Size { width: 635, height: 889 });
        assert_eq!(wallets.len(), 8);
    }

    #[test]
    fn a_size_larger_than_the_paper_shrinks_to_one_a_page() {
        let big = cells(Paper::A4, Layout::Size { width: 2032, height: 2540 });
        assert_eq!(big.len(), 1);
        assert!(inside(Paper::A4, big[0]));
        assert!(big[0].height > big[0].width);
        let sideways = cells(Paper::A4, Layout::Size { width: 4000, height: 1000 });
        assert!(sideways[0].height > sideways[0].width);
    }

    #[test]
    fn photos_are_shown_whole_and_centred() {
        let space = Area { x: 100, y: 100, width: 1000, height: 1000 };
        let wide = fit((2000, 1000), space, false);
        assert_eq!(
            wide,
            Fit {
                turn: false,
                crop: None,
                area: Area { x: 100, y: 350, width: 1000, height: 500 }
            }
        );
        let tall = fit((1000, 2000), space, false);
        assert_eq!(tall.area, Area { x: 350, y: 100, width: 500, height: 1000 });
    }

    #[test]
    fn photos_turn_to_suit_their_space_and_crop_to_fill_it() {
        let tall = Area { x: 0, y: 0, width: 1000, height: 1500 };
        let wide = fit((3000, 2000), tall, false);
        assert!(wide.turn);
        assert_eq!((wide.area.width, wide.area.height), (1000, 1500));
        let filled = fit((3000, 1000), tall, true);
        assert_eq!(filled, Fit { turn: true, crop: Some((0, 750, 1000, 1500)), area: tall });
        let square = Area { height: 1000, ..tall };
        assert_eq!(fit((3000, 1000), square, true).crop, Some((1000, 0, 1000, 1000)));
        assert!(!fit((1000, 1000), tall, false).turn);
        assert_eq!(dots(254), 300);
    }
}
