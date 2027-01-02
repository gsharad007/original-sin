//! A line of text stamped on exported copies, such as a copyright notice.
//!
//! The letters come from the Ubuntu typeface that ships with the app and are
//! filled here: light letters over a soft dark edge, so they read on any
//! photo.

use image::{ImageBuffer, Pixel, Rgba};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use sin_cast::{NearestFrom, pixel_count};
use sin_imaging::develop::Level;

/// Straight pieces each curve of a letter is drawn with.
const STEPS: u8 = 8;
/// Scanlines sampled per row of pixels.
const SAMPLES: u8 = 4;

/// Where on a photo the mark goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    /// The top left corner.
    TopLeft,
    /// The top right corner.
    TopRight,
    /// The bottom left corner.
    BottomLeft,
    /// The bottom right corner.
    #[default]
    BottomRight,
    /// The middle.
    Centre,
}

impl Corner {
    /// Every place, in the order a menu shows them.
    pub const ALL: [Self; 5] =
        [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight, Self::Centre];

    /// The place as a menu shows it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "Top left",
            Self::TopRight => "Top right",
            Self::BottomLeft => "Bottom left",
            Self::BottomRight => "Bottom right",
            Self::Centre => "Centre",
        }
    }
}

/// Text written on a photo, to mark it as the user's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watermark {
    /// The words written.
    pub text: String,
    /// Where they go.
    pub corner: Corner,
}

/// How much of each pixel the letters cover, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
struct Mask {
    width: u32,
    height: u32,
    cover: Vec<f32>,
}

impl Mask {
    fn at(&self, x: u32, y: u32) -> f32 {
        let index = usize::try_from(u64::from(y) * u64::from(self.width) + u64::from(x));
        index.ok().and_then(|i| self.cover.get(i)).copied().unwrap_or(0.0)
    }
}

/// Pixels of 8 or 16 bits a channel.
type Picture<L> = ImageBuffer<Rgba<L>, Vec<L>>;

/// Stamps the text on the picture, its letters sized to the picture.
pub fn stamp<L: Level>(image: &mut Picture<L>, watermark: &Watermark)
where
    Rgba<L>: Pixel<Subpixel = L>,
{
    let size = (f64::from(image.width().min(image.height())) * 0.045).max(10.0);
    let Some(mask) = letters(watermark.text.trim(), f32::nearest_from(size)) else { return };
    let margin = pixel_count(size * 0.6);
    let (x, y) = place(image, &mask, watermark.corner, margin);
    let edge = pixel_count(size / 14.0).max(1);
    paint(image, &mask, (x + edge, y + edge), 0.0, 0.55);
    paint(image, &mask, (x, y), 255.0, 0.85);
}

fn place<L: Level>(image: &Picture<L>, mask: &Mask, corner: Corner, margin: u32) -> (u32, u32)
where
    Rgba<L>: Pixel<Subpixel = L>,
{
    let right = image.width().saturating_sub(mask.width + margin);
    let bottom = image.height().saturating_sub(mask.height + margin);
    match corner {
        Corner::TopLeft => (margin, margin),
        Corner::TopRight => (right, margin),
        Corner::BottomLeft => (margin, bottom),
        Corner::BottomRight => (right, bottom),
        Corner::Centre => (
            image.width().saturating_sub(mask.width) / 2,
            image.height().saturating_sub(mask.height) / 2,
        ),
    }
}

fn paint<L: Level>(image: &mut Picture<L>, mask: &Mask, at: (u32, u32), ink: f32, alpha: f32)
where
    Rgba<L>: Pixel<Subpixel = L>,
{
    let (left, top) = at;
    for y in 0..mask.height.min(image.height().saturating_sub(top)) {
        for x in 0..mask.width.min(image.width().saturating_sub(left)) {
            let cover = mask.at(x, y) * alpha;
            let pixel = image.get_pixel_mut(left + x, top + y);
            for value in &mut pixel.0[..3] {
                let level = value.level();
                *value = L::of((ink - level).mul_add(cover, level));
            }
        }
    }
}

/// The text's letters laid out on one line and filled.
fn letters(text: &str, size: f32) -> Option<Mask> {
    let font = FontRef::new(epaint_default_fonts::UBUNTU_LIGHT).ok()?;
    let (scale, location) = (Size::new(size), LocationRef::default());
    let metrics = font.metrics(scale, location);
    let advances = font.glyph_metrics(scale, location);
    let (charmap, outlines) = (font.charmap(), font.outline_glyphs());
    let mut outline = Outline::default();
    let mut pen = 0.0;
    for letter in text.chars() {
        let glyph = charmap.map(letter).unwrap_or(GlyphId::NOTDEF);
        outline.origin = (pen, metrics.ascent);
        if let Some(shape) = outlines.get(glyph) {
            drop(shape.draw(DrawSettings::unhinted(scale, location), &mut outline));
        }
        outline.close();
        pen += advances.advance_width(glyph).unwrap_or(0.0);
    }
    let width = pixel_count(f64::from(pen).ceil());
    let height = pixel_count(f64::from(metrics.ascent - metrics.descent).ceil());
    (!outline.edges.is_empty()).then(|| outline.fill(width, height))
}

/// A letter's outline as straight edges, top-down in pixels.
#[derive(Default)]
struct Outline {
    edges: Vec<[(f32, f32); 2]>,
    start: (f32, f32),
    last: (f32, f32),
    origin: (f32, f32),
}

impl Outline {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.origin.0 + x, self.origin.1 - y)
    }

    fn edge(&mut self, to: (f32, f32)) {
        if to != self.last {
            self.edges.push([self.last, to]);
        }
        self.last = to;
    }

    fn curve(&mut self, along: impl Fn(f32) -> (f32, f32)) {
        for step in 1..=STEPS {
            self.edge(along(f32::from(step) / f32::from(STEPS)));
        }
    }

    /// Coverage by the non-zero rule, sampling a few scanlines a row and
    /// measuring each span's exact share of the pixels it crosses.
    fn fill(&self, width: u32, height: u32) -> Mask {
        let mut cover = vec![0.0_f32; usize::try_from(width * height).unwrap_or(0)];
        let share = 1.0 / f32::from(SAMPLES);
        for (row, line) in cover.chunks_exact_mut(usize::try_from(width).unwrap_or(1)).enumerate() {
            for sample in 0..SAMPLES {
                let y = (f32::from(sample) + 0.5).mul_add(share, row_of(row));
                self.spans(y).into_iter().for_each(|(from, to)| add_span(line, from, to, share));
            }
        }
        Mask { width, height, cover }
    }

    /// Stretches of one scanline inside the letters.
    fn spans(&self, y: f32) -> Vec<(f32, f32)> {
        let mut crossings: Vec<(f32, i32)> = self
            .edges
            .iter()
            .filter(|[a, b]| (a.1 <= y) != (b.1 <= y))
            .map(|[a, b]| {
                let x = ((y - a.1) / (b.1 - a.1)).mul_add(b.0 - a.0, a.0);
                (x, if b.1 > a.1 { 1 } else { -1 })
            })
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut spans = Vec::new();
        let mut winding = 0;
        for (&(at, turn), &(to, _)) in crossings.iter().zip(crossings.iter().skip(1)) {
            winding += turn;
            if winding != 0 {
                spans.push((at, to));
            }
        }
        spans
    }
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = self.point(x, y);
        self.last = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.edge(self.point(x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (from, control, to) = (self.last, self.point(cx0, cy0), self.point(x, y));
        self.curve(|t| {
            let u = 1.0 - t;
            let mix =
                |a: f32, b: f32, c: f32| (u * u).mul_add(a, (2.0 * u * t).mul_add(b, t * t * c));
            (mix(from.0, control.0, to.0), mix(from.1, control.1, to.1))
        });
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (from, first) = (self.last, self.point(cx0, cy0));
        let (second, to) = (self.point(cx1, cy1), self.point(x, y));
        self.curve(|t| {
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                (u * u * u).mul_add(
                    a,
                    (3.0 * u * u * t).mul_add(b, (3.0 * u * t * t).mul_add(c, t * t * t * d)),
                )
            };
            (mix(from.0, first.0, second.0, to.0), mix(from.1, first.1, second.1, to.1))
        });
    }

    fn close(&mut self) {
        let start = self.start;
        self.edge(start);
    }
}

fn row_of(row: usize) -> f32 {
    u16::try_from(row).map_or(f32::MAX, f32::from)
}

/// Adds `share` of each pixel's width that lies between `from` and `to`.
fn add_span(line: &mut [f32], from: f32, to: f32, share: f32) {
    let last = line.len();
    let first = pixel_count(f64::from(from.max(0.0).floor()) + 1.0) - 1;
    let end = pixel_count(f64::from(to.max(0.0).ceil()) + 1.0) - 1;
    let pixels = usize::try_from(first).unwrap_or(last)..usize::try_from(end).unwrap_or(last);
    for (index, value) in line.iter_mut().enumerate().take(pixels.end).skip(pixels.start) {
        let left = row_of(index);
        let inside = (to.min(left + 1.0) - from.max(left)).max(0.0);
        *value = inside.mul_add(share, *value).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    #[test]
    fn cubic_curves_are_followed_and_closed() {
        let mut outline =
            Outline { edges: Vec::new(), start: (0.0, 0.0), last: (0.0, 0.0), origin: (1.0, 20.0) };
        outline.move_to(0.0, 0.0);
        outline.curve_to(0.0, 10.0, 10.0, 10.0, 10.0, 0.0);
        outline.close();
        assert_eq!(outline.last, (1.0, 20.0), "back where it started");
        let top = outline.edges.iter().map(|[from, _]| from.1).fold(f32::MAX, f32::min);
        assert!((top - 12.5).abs() < 0.01, "the curve peaks halfway: {top}");
        assert!(outline.fill(12, 20).cover.iter().any(|cover| *cover > 0.9));
    }

    fn grey(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba([120, 120, 120, 255]))
    }

    fn changed(image: &RgbaImage) -> Vec<(u32, u32)> {
        let plain = grey(image.width(), image.height());
        let differs = |(x, y): &(u32, u32)| image.get_pixel(*x, *y) != plain.get_pixel(*x, *y);
        let all = (0..image.height()).flat_map(|y| (0..image.width()).map(move |x| (x, y)));
        all.filter(differs).collect()
    }

    #[test]
    fn letters_are_filled_with_soft_edges() {
        let mask = letters("\u{a9} Ada 2024", 40.0).expect("mask");
        assert!(mask.width > 100 && mask.height >= 40);
        assert!(mask.cover.iter().any(|&c| c > 0.99), "solid strokes");
        assert!(mask.cover.iter().any(|&c| c > 0.05 && c < 0.95), "smooth edges");
        assert!(mask.cover.iter().all(|&c| (0.0..=1.0).contains(&c)));
        assert!(letters("   ", 40.0).is_none());
    }

    #[test]
    fn the_picture_shows_through_the_letters() {
        let mut image = RgbaImage::from_pixel(400, 300, Rgba([0, 0, 0, 255]));
        stamp(&mut image, &Watermark { text: "Original".into(), corner: Corner::Centre });
        let lightest = image.pixels().map(|pixel| pixel.0[0]).max();
        // WHY: 217 is 0.85 of full light, which thin letters do not quite reach
        assert!(lightest.is_some_and(|level| (150..=217).contains(&level)), "{lightest:?}");
        assert!(image.pixels().filter(|pixel| pixel.0[0] == 0).count() > 400 * 300 / 2);
    }

    #[test]
    fn the_text_lands_in_the_chosen_corner() {
        for (corner, right, low) in [
            (Corner::BottomRight, true, true),
            (Corner::TopLeft, false, false),
            (Corner::TopRight, true, false),
            (Corner::BottomLeft, false, true),
        ] {
            let mut image = grey(400, 300);
            stamp(&mut image, &Watermark { text: "Original".into(), corner });
            let marked = changed(&image);
            assert!(!marked.is_empty(), "{}", corner.name());
            assert!(marked.iter().all(|&(x, y)| (x > 200) == right && (y > 150) == low));
        }
        let mut centred = grey(400, 300);
        stamp(&mut centred, &Watermark { text: "Mid".into(), corner: Corner::Centre });
        assert!(changed(&centred).iter().all(|&(x, y)| (100..300).contains(&x) && y > 100));
    }

    #[test]
    fn a_tiny_picture_is_left_whole() {
        let mut image = grey(8, 8);
        stamp(&mut image, &Watermark { text: "A long notice".into(), corner: Corner::TopLeft });
        assert_eq!(image.dimensions(), (8, 8));
        let mut blank = grey(100, 100);
        stamp(&mut blank, &Watermark { text: String::new(), corner: Corner::Centre });
        assert_eq!(changed(&blank), Vec::<(u32, u32)>::new());
    }
}
