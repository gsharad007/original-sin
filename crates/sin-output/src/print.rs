//! Prints: the chosen photos laid out on pages of paper and written as a
//! PDF, which the system's PDF viewer prints. Originals are only read.

mod layout;
mod pdf;

use std::fs;
use std::path::{Path, PathBuf};

use image::DynamicImage;

use sin_catalog::{Making, xmp};
use sin_engine::Cancel;

pub use self::layout::{Area, Fit, cells, dots, fit};
use self::pdf::Placed;
use crate::sheet::SheetItem;
use sin_imaging::develop::developed;
use sin_imaging::files::create_free;
use sin_imaging::kept::each_counted;
use sin_imaging::picture::{decode_at, encode_jpeg, rotated};

/// A sheet of paper, upright, in tenths of a millimetre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paper {
    /// The paper's name.
    pub name: &'static str,
    /// Its width.
    pub width: u32,
    /// Its height.
    pub height: u32,
}

impl Paper {
    /// A4: 210 by 297 mm.
    pub const A4: Self = Self { name: "A4", width: 2100, height: 2970 };
    /// US Letter: 8.5 by 11 inches.
    pub const LETTER: Self = Self { name: "Letter", width: 2159, height: 2794 };
    /// Every paper, in the order a menu shows them.
    pub const ALL: [Self; 2] = [Self::A4, Self::LETTER];
}

/// How photos are spread over each page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// So many photos across and down every page.
    Grid {
        /// Photos across each page.
        across: u32,
        /// Photos down each page.
        down: u32,
    },
    /// Prints of one size in tenths of a millimetre, as many as fit.
    Size {
        /// The width of each print.
        width: u32,
        /// The height of each print.
        height: u32,
    },
}

impl Layout {
    /// Every layout offered, with the name a menu shows.
    pub const ALL: [(&'static str, Self); 8] = [
        ("Full page", Self::Grid { across: 1, down: 1 }),
        ("Two a page", Self::Grid { across: 1, down: 2 }),
        ("Four a page", Self::Grid { across: 2, down: 2 }),
        ("Nine a page", Self::Grid { across: 3, down: 3 }),
        ("Twenty a page", Self::Grid { across: 4, down: 5 }),
        ("4\u{d7}6 in (10\u{d7}15 cm)", Self::Size { width: 1016, height: 1524 }),
        ("5\u{d7}7 in (13\u{d7}18 cm)", Self::Size { width: 1270, height: 1778 }),
        ("8\u{d7}10 in (20\u{d7}25 cm)", Self::Size { width: 2032, height: 2540 }),
    ];

    /// The layout's name in the menu, or `Custom` if it is not one offered.
    #[must_use]
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, layout)| *layout == self).map_or("Custom", |(name, _)| name)
    }
}

/// What printed pages say they are.
pub const WHAT: &str = "printed pages";

/// How photos are printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintOptions {
    /// The paper.
    pub paper: Paper,
    /// How photos are spread over each page.
    pub layout: Layout,
    /// Crop photos to fill their spaces rather than show them whole.
    pub fill: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self { paper: Paper::A4, layout: Layout::ALL[0].1, fill: false }
    }
}

impl PrintOptions {
    /// How pages of these photos are made.
    #[must_use]
    pub fn making(&self, items: &[SheetItem]) -> Making {
        let making = Making::new(WHAT, items.iter().map(SheetItem::original).collect());
        let making = making.with("Paper", &self.paper.name).with("Fill", &self.fill);
        match self.layout {
            Layout::Grid { across, down } => making.with("Across", &across).with("Down", &down),
            Layout::Size { width, height } => making.with("Width", &width).with("Height", &height),
        }
    }

    /// How pages were made, read back from what they say; none if that is
    /// not a paper and a layout this version offers.
    #[must_use]
    pub fn from_making(making: &Making) -> Option<Self> {
        let paper = Paper::ALL.into_iter().find(|p| Some(p.name) == making.text("Paper"))?;
        let grid = making.value("Across").zip(making.value("Down"));
        let grid = grid.map(|(across, down)| Layout::Grid { across, down });
        let size = making.value("Width").zip(making.value("Height"));
        let said = grid.or_else(|| size.map(|(width, height)| Layout::Size { width, height }));
        let (_, layout) = Layout::ALL.into_iter().find(|(_, layout)| Some(*layout) == said)?;
        Some(Self { paper, layout, fill: making.value("Fill")? })
    }

    /// How many photos each page holds; at least one.
    #[must_use]
    pub fn per_page(&self) -> usize {
        cells(self.paper, self.layout).len().max(1)
    }

    /// How many pages `photos` photos take.
    #[must_use]
    pub fn pages(&self, photos: usize) -> usize {
        photos.div_ceil(self.per_page())
    }
}

/// The pages, ready to save or print.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printed {
    /// The pages as a PDF file.
    pub pdf: Vec<u8>,
    /// How many pages there are.
    pub pages: usize,
    /// Photos that could not be read, whose spaces stay blank.
    pub missing: usize,
}

/// Lays out and draws every photo at 300 dots an inch, with its edits and
/// turn, and writes the pages, which say how they were made.
///
/// # Errors
///
/// Fails when the work is stopped.
pub fn render(
    root: &Path,
    items: &[SheetItem],
    options: PrintOptions,
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<Printed, String> {
    let spaces = cells(options.paper, options.layout);
    let drawn = each_counted(items, (cancel, report), |n, item| {
        let space = spaces.get(n.checked_rem(spaces.len()).unwrap_or_default());
        space.and_then(|&space| draw(root, item, space, options.fill))
    });
    let drawn: Vec<Option<Placed>> =
        drawn.into_iter().collect::<Option<_>>().ok_or("Stopped making the pages.")?;
    let missing = drawn.iter().filter(|placed| placed.is_none()).count();
    let pages: Vec<Vec<Placed>> =
        drawn.chunks(spaces.len()).map(|page| page.iter().flatten().cloned().collect()).collect();
    let packet = xmp::telling(None, &options.making(items));
    Ok(Printed { pdf: pdf::document(options.paper, &pages, &packet), pages: pages.len(), missing })
}

fn draw(root: &Path, item: &SheetItem, space: Area, fill: bool) -> Option<Placed> {
    let source = root.join(&item.relative);
    // WHY: twice the space's longest side leaves room to crop a panorama
    let side = 2 * dots(space.width.max(space.height));
    let picture = decode_at(&fs::read(&source).ok()?, &source, side)?;
    let developed = developed(&picture, &item.develop, Some(side));
    let turned = rotated(DynamicImage::ImageRgba8(developed), item.rotation);
    let fit = fit((turned.width(), turned.height()), space, fill);
    let mut picture = if fit.turn { turned.rotate90() } else { turned };
    if let Some((x, y, width, height)) = fit.crop {
        picture = picture.crop_imm(x, y, width, height);
    }
    let (width, height) = (dots(fit.area.width), dots(fit.area.height));
    if picture.width() > width {
        picture = sin_imaging::scale::resized(&picture, width, height);
    }
    let pixels = (picture.width(), picture.height());
    Some(Placed { jpeg: encode_jpeg(&picture, 92), pixels, area: fit.area })
}

/// Saves the pages in `folder` without replacing anything there.
///
/// # Errors
///
/// Fails when the folder or a page cannot be written.
pub fn save(pdf: &[u8], folder: &Path, file_name: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    create_free(folder, file_name, pdf)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use image::{Rgb, RgbImage};
    use sin_catalog::{Develop, Rotation};
    use sin_core::ContentHash;

    use super::*;

    fn item(name: &str, turns: u8) -> SheetItem {
        SheetItem {
            relative: name.into(),
            content: ContentHash::from_bytes([0; 32]),
            rotation: Rotation::quarter_turns(turns),
            develop: Develop::default(),
        }
    }

    fn library() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temp");
        let wide = DynamicImage::ImageRgb8(RgbImage::from_pixel(600, 400, Rgb([200, 30, 30])));
        fs::write(root.path().join("a.jpg"), encode_jpeg(&wide, 90)).expect("write");
        root
    }

    #[test]
    fn photos_fill_pages_in_order_and_broken_ones_leave_a_gap() {
        let root = library();
        let options = PrintOptions { layout: Layout::ALL[1].1, ..PrintOptions::default() };
        let items = [item("a.jpg", 0), item("gone.jpg", 0), item("a.jpg", 1)];
        let count = AtomicUsize::new(0);
        let report = |_| {
            count.fetch_add(1, Ordering::Relaxed);
        };
        let printed =
            render(root.path(), &items, options, &Cancel::default(), &report).expect("printed");
        assert_eq!((printed.pages, printed.missing), (2, 1));
        assert_eq!(count.into_inner(), 3);
        let text = String::from_utf8_lossy(&printed.pdf);
        assert_eq!(text.matches("/DCTDecode").count(), 2);
        assert_eq!(options.pages(3), 2);
        assert_eq!(PrintOptions::default().per_page(), 1);
    }

    #[test]
    fn small_photos_are_not_blown_up_and_big_ones_are_cut_down() {
        let root = library();
        let space = Area { x: 0, y: 0, width: 254, height: 254 };
        let small = draw(root.path(), &item("a.jpg", 0), space, true).expect("drawn");
        assert_eq!(small.pixels, (300, 300));
        let big = Area { width: 2540, height: 2540, ..space };
        let whole = draw(root.path(), &item("a.jpg", 0), big, false).expect("drawn");
        assert_eq!(whole.pixels, (600, 400));
        assert_eq!(draw(root.path(), &item("gone.jpg", 0), space, false), None);
    }

    #[test]
    fn a_cancelled_print_stops_and_pages_are_saved_beside_others() {
        let root = library();
        let cancel = Cancel::default();
        cancel.request();
        let stopped =
            render(root.path(), &[item("a.jpg", 0)], PrintOptions::default(), &cancel, &|_| {});
        assert_eq!(stopped, Err("Stopped making the pages.".to_owned()));
        let folder = root.path().join("prints");
        let first = save(b"%PDF-1.7", &folder, "photos.pdf").expect("saved");
        let second = save(b"%PDF-1.7", &folder, "photos.pdf").expect("saved");
        assert_ne!(first, second);
        assert_eq!(fs::read(first).expect("read"), b"%PDF-1.7");
        assert_eq!(Layout::ALL[5].1.name(), "4\u{d7}6 in (10\u{d7}15 cm)");
        assert_eq!(Layout::Grid { across: 7, down: 7 }.name(), "Custom");
    }

    #[test]
    fn every_choice_of_paper_and_layout_reads_back() {
        for (_, layout) in Layout::ALL {
            let options = PrintOptions { paper: Paper::LETTER, layout, fill: true };
            let made = options.making(&[item("a.jpg", 1)]);
            assert_eq!(PrintOptions::from_making(&made), Some(options));
        }
        let none =
            PrintOptions { layout: Layout::Grid { across: 0, down: 1 }, ..PrintOptions::default() };
        assert_eq!(PrintOptions::from_making(&none.making(&[])), None);
    }
}
