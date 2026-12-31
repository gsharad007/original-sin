//! A contact sheet: many photos on one page, for printing or sharing.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{DynamicImage, Rgba, RgbaImage};
use rayon::prelude::*;
use sin_catalog::{Develop, Making, Original, Rotation};
use sin_core::ContentHash;

use crate::embed::embed;
use sin_imaging::files::create_free;
use sin_imaging::laid::lay;
use sin_imaging::picture::{
    LARGE_THUMB_SIDE, developed_thumbnail_at, encode_jpeg, fitted, rotated,
};

/// A photo for a contact sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetItem {
    /// The photo, relative to the library.
    pub relative: PathBuf,
    /// The hash of its bytes, which names its thumbnail.
    pub content: ContentHash,
    /// How it is turned.
    pub rotation: Rotation,
    /// Its edits.
    pub develop: Develop,
}

impl SheetItem {
    /// The photo as the record of what is made from it keeps it.
    #[must_use]
    pub fn original(&self) -> Original {
        let edits = (self.rotation, self.develop.clone());
        Original::new(&self.relative, self.content, edits)
    }
}

/// What a contact sheet says it is.
pub const WHAT: &str = "contact sheet";

/// How a contact sheet's photos are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Photos in each row.
    pub columns: u32,
    /// The side of each photo's square, in pixels.
    pub cell: u32,
    /// The space between photos and around them, in pixels.
    pub gap: u32,
}

impl Default for Layout {
    fn default() -> Self {
        Self { columns: 5, cell: 240, gap: 12 }
    }
}

impl Layout {
    /// How a sheet of these photos laid out so is made.
    #[must_use]
    pub fn making(self, items: &[SheetItem]) -> Making {
        Making::new(WHAT, items.iter().map(SheetItem::original).collect())
            .with("Columns", &self.columns)
            .with("Cell", &self.cell)
            .with("Gap", &self.gap)
    }

    /// How a sheet was laid out, read back from what it says; none if that
    /// is not a layout, or one too large to draw.
    #[must_use]
    pub fn from_making(making: &Making) -> Option<Self> {
        let within = |name, sizes: RangeInclusive<u32>| {
            making.value(name).filter(|size| sizes.contains(size))
        };
        let (columns, cell) = (within("Columns", 1..=20)?, within("Cell", 16..=1000)?);
        Some(Self { columns, cell, gap: within("Gap", 0..=100)? })
    }
}

/// Lays the photos out in rows on a white page.
#[must_use]
pub fn compose(
    root: &Path,
    items: &[SheetItem],
    layout: Layout,
    cache: Option<&Path>,
) -> RgbaImage {
    let columns = layout.columns.max(1);
    let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
    let rows = count.div_ceil(columns).max(1);
    let step = layout.cell + layout.gap;
    let mut page = RgbaImage::from_pixel(
        columns * step + layout.gap,
        rows * step + layout.gap,
        Rgba([255; 4]),
    );
    let tiles: Vec<Option<RgbaImage>> =
        items.par_iter().map(|item| tile(root, item, layout.cell, cache)).collect();
    for (index, tile) in (0..count).zip(tiles) {
        let Some(tile) = tile else { continue };
        let x = layout.gap + (index % columns) * step + (layout.cell - tile.width()) / 2;
        let y = layout.gap + (index / columns) * step + (layout.cell - tile.height()) / 2;
        lay(&mut page, &tile, (i64::from(x), i64::from(y)));
    }
    page
}

fn tile(root: &Path, item: &SheetItem, cell: u32, cache: Option<&Path>) -> Option<RgbaImage> {
    // WHY: the usual thumbnail is about as large as a cell, and shrunk by so little it would blur
    let larger = (&item.develop, LARGE_THUMB_SIDE);
    let photo = (root, item.relative.as_path());
    let small = developed_thumbnail_at(photo, (item.content, cache), larger)?;
    let turned = rotated(DynamicImage::ImageRgba8(small), item.rotation);
    Some(filling(&turned, cell))
}

/// The photo as large as a cell of this size has room for.
fn filling(photo: &DynamicImage, cell: u32) -> RgbaImage {
    let fit = fitted(photo.clone(), cell);
    if fit.width().max(fit.height()) == cell {
        return fit.into_rgba8();
    }
    fit.resize(cell, cell, FilterType::CatmullRom).into_rgba8()
}

/// Saves the sheet in the folder as a JPEG that says how it was made,
/// under a name numbered if it is taken.
///
/// # Errors
///
/// Fails when the sheet cannot be encoded or written.
pub fn save(
    page: &RgbaImage,
    (folder, file_name): (&Path, &str),
    making: &Making,
) -> std::io::Result<PathBuf> {
    let jpeg = encode_jpeg(&DynamicImage::ImageRgba8(page.clone()), 90);
    let jpeg = embed(&jpeg, None, making).map_err(std::io::Error::other)?;
    create_free(folder, file_name, &jpeg)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use image::{Rgb, RgbImage};

    use super::*;

    #[test]
    fn a_sheet_has_a_cell_per_photo_and_skips_broken_ones() {
        let root = tempfile::tempdir().expect("temp");
        let red = DynamicImage::ImageRgb8(RgbImage::from_pixel(100, 50, Rgb([250, 0, 0])));
        fs::write(root.path().join("a.jpg"), encode_jpeg(&red, 95)).expect("write");
        let item = |name: &str, n: u8| SheetItem {
            relative: name.into(),
            content: ContentHash::from_bytes([n; 32]),
            rotation: Rotation::default(),
            develop: Develop::default(),
        };
        let items = [item("a.jpg", 1), item("gone.jpg", 2), item("a.jpg", 3)];
        let layout = Layout { columns: 2, cell: 40, gap: 4 };
        let page = compose(root.path(), &items, layout, None);
        assert_eq!(page.dimensions(), (2 * 44 + 4, 2 * 44 + 4));
        assert!(page.get_pixel(24, 24).0[0] > 200 && page.get_pixel(24, 24).0[1] < 60);
        assert_eq!(page.get_pixel(68, 24).0, [255; 4]);
        let ink = page.enumerate_pixels().filter(|(_, y, pixel)| *y >= 44 && pixel.0[1] < 128);
        let (across, down): (Vec<_>, Vec<_>) = ink.map(|(x, y, _)| (x, y)).unzip();
        let ends = |at: &[u32]| (at.iter().min().copied(), at.iter().max().copied());
        assert_eq!(ends(&across), (Some(4), Some(43)), "the third is below the first");
        assert_eq!(ends(&down), (Some(58), Some(77)), "in the middle of its cell");
        let saved = save(&page, (root.path(), "sheet.jpg"), &layout.making(&items)).expect("save");
        assert_eq!(image::image_dimensions(&saved).expect("dims"), page.dimensions());
        let said = sin_catalog::xmp::making_in(&fs::read(saved).expect("read"));
        assert_eq!(said, Some(layout.making(&items)));
        assert_eq!(said.as_ref().and_then(Layout::from_making), Some(layout));
        let vast = Layout { columns: 4_000_000_000, ..layout }.making(&items);
        assert_eq!(Layout::from_making(&vast), None);
    }

    #[test]
    fn a_photo_fills_its_cell_whatever_its_size() {
        for (width, height) in [(10, 5), (40, 20), (300, 150)] {
            let photo = DynamicImage::new_rgb8(width, height);
            assert_eq!(filling(&photo, 40).dimensions(), (40, 20));
        }
    }

    #[test]
    fn an_empty_sheet_is_one_blank_row() {
        let root = tempfile::tempdir().expect("temp");
        let page = compose(root.path(), &[], Layout { columns: 0, ..Layout::default() }, None);
        assert_eq!(page.height(), 240 + 2 * 12);
    }
}
