//! Files built here, item by item, for what the fixtures do not show:
//! items kept in the `meta` box, a gain map's tone-mapped picture as the
//! primary one, and grids that do not add up.

use image::GenericImageView;

use super::{TURNED, boxed, picture};
use crate::decode;
use crate::items::Items;

/// The AV1 picture of a fixture, 64 x 48.
fn av1() -> Vec<u8> {
    let items = Items::read(TURNED).expect("items");
    items.data(items.primary).expect("its picture")
}

/// An item: its id, its kind and its bytes.
type Item = (u16, [u8; 4], Vec<u8>);
/// One item referring to others by a link of a kind.
type Link<'a> = ([u8; 4], u16, &'a [u16]);

fn count(n: usize) -> [u8; 2] {
    u16::try_from(n).expect("few").to_be_bytes()
}

/// A file whose `items` are stored in `idat` (version 1 of `iloc`), with
/// `primary` shown, items referring to others by `links`, and those in
/// `sized` 64 x 48 by `ispe`.
fn built(primary: u16, items: &[Item], links: &[Link<'_>], sized: &[u16]) -> Vec<u8> {
    built_sized(primary, items, links, sized, (64, 48))
}

/// As `built`, with those in `sized` of the size `size`.
fn built_sized(
    primary: u16,
    items: &[Item],
    links: &[Link<'_>],
    sized: &[u16],
    size: (u32, u32),
) -> Vec<u8> {
    let pitm = boxed(*b"pitm", &[&[0, 0, 0, 0][..], &primary.to_be_bytes()].concat());
    let inside = [pitm, stored(items).concat(), iref(links), iprp(sized, size)].concat();
    let meta = boxed(*b"meta", &[&[0; 4][..], &inside].concat());
    [boxed(*b"ftyp", b"avif\0\0\0\0mif1"), meta].concat()
}

/// The `iinf`, `iloc` and `idat` boxes that name and hold the items.
fn stored(items: &[Item]) -> [Vec<u8>; 3] {
    let mut infos = [&[0, 0, 0, 0][..], &count(items.len())].concat();
    let mut iloc = [&[1, 0, 0, 0, 0x44, 0][..], &count(items.len())].concat();
    let mut idat = Vec::new();
    for (id, kind, data) in items {
        let infe = [&[2, 0, 0, 0][..], &id.to_be_bytes(), &[0, 0], kind, &[0]].concat();
        infos.extend(boxed(*b"infe", &infe));
        let at = u32::try_from(idat.len()).expect("small").to_be_bytes();
        let length = u32::try_from(data.len()).expect("small").to_be_bytes();
        iloc.extend([&id.to_be_bytes()[..], &[0, 1, 0, 0, 0, 1], &at, &length].concat());
        idat.extend_from_slice(data);
    }
    [boxed(*b"iinf", &infos), boxed(*b"iloc", &iloc), boxed(*b"idat", &idat)]
}

fn iref(links: &[Link<'_>]) -> Vec<u8> {
    let mut iref = vec![0, 0, 0, 0];
    for (kind, from, to) in links {
        let to: Vec<u8> = to.iter().flat_map(|id| id.to_be_bytes()).collect();
        iref.extend(boxed(*kind, &[&from.to_be_bytes()[..], &count(to.len() / 2), &to].concat()));
    }
    boxed(*b"iref", &iref)
}

/// Properties giving the items `sized` the size `width` x `height`.
fn iprp(sized: &[u16], (width, height): (u32, u32)) -> Vec<u8> {
    let ispe = [&[0; 4][..], &width.to_be_bytes(), &height.to_be_bytes()].concat();
    let items = u32::try_from(sized.len()).expect("few").to_be_bytes();
    let mut ipma = [&[0, 0, 0, 0][..], &items].concat();
    for id in sized {
        ipma.extend([&id.to_be_bytes()[..], &[1, 0x81]].concat());
    }
    boxed(*b"iprp", &[boxed(*b"ipco", &boxed(*b"ispe", &ispe)), boxed(*b"ipma", &ipma)].concat())
}

/// A grid's description: its rows and columns, and its size.
fn grid_of(rows: u8, columns: u8, (width, height): (u16, u16)) -> Vec<u8> {
    [&[0, 0, rows - 1, columns - 1][..], &width.to_be_bytes(), &height.to_be_bytes()].concat()
}

#[test]
fn items_kept_in_the_meta_box_are_read() {
    let file = built(1, &[(1, *b"av01", av1())], &[], &[1]);
    let one = picture(&file);
    assert_eq!(one.dimensions(), (64, 48), "the fixture's picture, not turned this time");
    let tiles = std::iter::once((1, *b"grid", grid_of(2, 2, (120, 90))));
    let tiles: Vec<_> = tiles.chain((2..=5).map(|id| (id, *b"av01", av1()))).collect();
    let grid = built(1, &tiles, &[(*b"dimg", 1, &[2, 3, 4, 5])], &[2, 3, 4, 5]);
    let whole = picture(&grid);
    assert_eq!(whole.dimensions(), (120, 90));
    let (tile, again) = (one.get_pixel(5, 5), whole.get_pixel(64 + 5, 48 + 5));
    assert_eq!(tile, again, "the bottom right tile is the same picture");
}

#[test]
fn a_gain_maps_base_picture_is_shown() {
    let items = [(1, *b"av01", av1()), (2, *b"tmap", vec![0; 8]), (3, *b"av01", vec![0; 8])];
    let file = built(2, &items, &[(*b"dimg", 2, &[1, 3])], &[1, 3]);
    assert_eq!(picture(&file).dimensions(), (64, 48));
}

#[test]
fn grids_that_do_not_add_up_are_refused() {
    let tiles = |grid: Vec<u8>| {
        let all = std::iter::once((1, *b"grid", grid));
        all.chain((2..=5).map(|id| (id, *b"av01", av1()))).collect::<Vec<_>>()
    };
    let refused = |grid: Vec<u8>, links: &[u16], sized: &[u16]| {
        decode(&built(1, &tiles(grid), &[(*b"dimg", 1, links)], sized)).is_none()
    };
    let all = [2, 3, 4, 5];
    assert!(!refused(grid_of(2, 2, (128, 96)), &all, &all), "a grid that adds up is read");
    assert!(refused(grid_of(2, 2, (128, 96)), &[2, 3, 4], &all), "a tile short");
    assert!(refused(grid_of(2, 2, (129, 96)), &all, &all), "tiles not covering it");
    assert!(refused(grid_of(2, 2, (128, 96)), &all, &[2, 3, 4]), "a tile of no said size");
    assert!(refused(grid_of(2, 2, (0, 96)), &all, &all), "nothing to show");
    let mut wide = grid_of(2, 2, (128, 96));
    wide[0] = 1;
    assert!(refused(wide, &all, &all), "a version not known");
}

#[test]
fn a_grid_of_tiles_too_large_to_count_is_refused() {
    let items = std::iter::once((1, *b"grid", grid_of(2, 2, (128, 96))));
    let items: Vec<_> = items.chain((2..=5).map(|id| (id, *b"av01", av1()))).collect();
    let links: [Link<'_>; 1] = [(*b"dimg", 1, &[2, 3, 4, 5])];
    let file = built_sized(1, &items, &links, &[2, 3, 4, 5], (u32::MAX, u32::MAX));
    assert!(decode(&file).is_none());
}
