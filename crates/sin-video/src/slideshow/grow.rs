//! Watch them grow: a video of one person through the years, their eyes
//! kept in one place.
//!
//! Each photo is turned, sized and moved so the eyes sit in the same
//! place, and the slideshow's machinery makes the video, with each face
//! melting into the next if wanted, the month and year in a corner, and
//! music.
//!
//! The eyes are found again on each photo, near the face the library
//! marked, by the face detector that ships with the app. Where it finds
//! none, the marked box stands in for them.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::{DynamicImage, Rgba, RgbaImage, imageops};
use rayon::prelude::*;
use sin_catalog::{Area, Develop, Making, Original, Rotation};
use sin_engine::Cancel;
use sin_faces::{Detector, Found};

use super::frames::{Card, Timing};
use super::record::{Shown, told, without};
use super::{Plan, RATE, Size, made};
use crate::trim::STOPPED;
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_imaging::video::ffmpeg;
use sin_output::sheet::SheetItem;
use sin_output::watermark::{self, Corner, Watermark};
use sin_stitch::collage::load;

/// What a growing-up video says it is.
pub const WHAT: &str = "growing-up video";
/// What comes after the person's name in the video's.
const NAMED: &str = " growing up";
/// Where the point between the eyes goes, as shares of the frame across
/// and down.
const EYES_AT: (f64, f64) = (0.5, 0.42);
/// How far apart the eyes are, as a share of the frame's shorter side.
const EYES_APART: f64 = 0.16;
/// Where the eyes sit in a face's box, as shares of its width and height
/// from its middle, and how far apart, as a share of its width: for when
/// the detector finds no eyes. Measured on the face tests' portraits.
const BOX_EYES: (f64, f64, f64) = (0.0, -0.12, 0.47);
/// How long the first photo holds, and the last, in seconds.
const HOLD: (f64, f64) = (1.0, 2.0);
/// The largest a photo is read, along its longer side.
const LARGEST: u32 = 4096;
/// The most a face may lean for its eyes to be trusted, in radians.
const MOST_LEAN: f64 = std::f64::consts::FRAC_PI_4;

/// How fast the photos follow each other, in frames each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// The pace as a menu shows it.
    pub name: &'static str,
    /// How many frames each photo is shown for.
    pub frames: u32,
}

impl Pace {
    /// Every pace, in the order a menu shows them.
    pub const ALL: [Self; 3] = [
        Self { name: "Quick", frames: 6 },
        Self { name: "Steady", frames: 12 },
        Self { name: "Slow", frames: 24 },
    ];

    /// How long each photo shows, in seconds.
    #[must_use]
    pub fn seconds(self) -> f64 {
        f64::from(self.frames) / f64::from(RATE)
    }
}

/// How a video of one person growing up is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrowOptions {
    /// The video's frame size.
    pub size: Size,
    /// How fast the photos follow each other.
    pub pace: Pace,
    /// Each face melts into the next; otherwise they cut.
    pub blend: bool,
    /// The month and year each photo was taken, in a corner.
    pub dates: bool,
}

impl GrowOptions {
    /// How a video of these photos is made, but for its music.
    fn making(&self, photos: &[&Grown]) -> Making {
        let originals = photos.iter().map(|grown| grown.original()).collect();
        Making::new(WHAT, originals)
            .with("Size", &self.size.written())
            .with("Frames", &self.pace.frames)
            .with("Blend", &self.blend)
            .with("Dates", &self.dates)
    }

    /// How a video was made, but for its music, read back from what it
    /// says; none if that is not how this version makes one.
    #[must_use]
    pub fn from_making(making: &Making) -> Option<Self> {
        let frames: u32 = making.value("Frames")?;
        let pace = Pace::ALL.into_iter().find(|pace| pace.frames == frames)?;
        let (blend, dates) = (making.value("Blend")?, making.value("Dates")?);
        Some(Self { size: Size::of(making)?, pace, blend, dates })
    }
}

impl Default for GrowOptions {
    fn default() -> Self {
        Self { size: Size::ALL[2], pace: Pace::ALL[1], blend: true, dates: true }
    }
}

/// One photo of the person: the photo with its edits and turn, their face
/// as the library marked it, before the edits and turn, and the words for
/// when it was taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grown {
    /// The photo, with its edits and turn.
    pub item: SheetItem,
    /// Their face, as the library marked it, before the edits and turn.
    pub face: Area,
    /// When it was taken, in words.
    pub when: String,
}

impl Grown {
    /// The photo as the video's record keeps it, with where the face is and
    /// the words shown.
    fn original(&self) -> Original {
        let [x, y, w, h] = self.face.fractions();
        self.item.original().with("Face", &format!("{x} {y} {w} {h}")).with("When", &self.when)
    }
}

impl Grown {
    /// The photo as a video's record tells of it, now found as `item`; none
    /// if it does not say where the face is.
    #[must_use]
    pub fn from_original(item: SheetItem, said: &Original) -> Option<Self> {
        let face = said.text("Face")?.split(' ').map(|part| part.parse().ok());
        let face: Vec<f64> = face.collect::<Option<_>>()?;
        let &[x, y, w, h] = face.as_slice() else { return None };
        let when = said.text("When").unwrap_or_default().to_owned();
        Some(Self { item, face: Area::from_fractions(x, y, w, h)?, when })
    }
}

/// Whose video this is, by its name.
#[must_use]
pub fn whose(video: &Path) -> String {
    let stem = video.file_stem().unwrap_or_default().to_string_lossy();
    stem.rsplit_once(NAMED).map_or(&*stem, |(person, _)| person).to_owned()
}

/// How many steps making the video of this many photos takes, before the
/// music: one for each photo, and a few more for holding the first and
/// last.
#[must_use]
pub fn steps(photos: usize, pace: Pace) -> usize {
    slides(photos, pace).len()
}

/// Which photo each slide shows: the first and last for long enough to
/// hold them.
fn slides(photos: usize, pace: Pace) -> Vec<usize> {
    let Some(last) = photos.checked_sub(1) else { return Vec::new() };
    let mut slides = vec![0; held(HOLD.0, pace)];
    if last > 0 {
        slides.extend(1..last);
        slides.extend(std::iter::repeat_n(last, held(HOLD.1, pace)));
    }
    slides
}

/// How many slides, at least one, hold a photo for the seconds given.
fn held(seconds: f64, pace: Pace) -> usize {
    let slides = (seconds / pace.seconds()).ceil();
    if slides >= 1.0 { whole(slides) } else { 1 }
}

/// Makes the video of the person's photos, oldest first, and gives its
/// path in the library's Slideshows folder. The video says how it was made.
///
/// It tells how many steps are done as it goes (see [`steps`]), and one
/// more once the music is added. Stopping it, or failing, leaves nothing
/// behind.
///
/// # Errors
///
/// Fails when the photos cannot be read or `ffmpeg` cannot make the video.
pub fn make(
    (root, person): (&Path, &str),
    photos: &[Grown],
    (options, music): (&GrowOptions, Option<&Path>),
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<PathBuf, String> {
    if photos.len() < 2 {
        return Err("A growing-up video needs photos from at least two days.".to_owned());
    }
    let program = &ffmpeg().ok_or("Making a video needs ffmpeg.")?;
    let drawer = Drawer::new(root, photos, options);
    let draw = |at: usize| drawer.draw(at);
    let name = format!("{}{NAMED}.mp4", file_safe(person));
    let (size, timing, count) = (options.size, timing(options), drawer.slides.len());
    let plan = Plan { size, timing, music, name: &name, count, draw: &draw };
    let stopped = |why| if why == STOPPED { "Stopped making the video.".to_owned() } else { why };
    let video = made(program, root, &plan, (cancel, report)).map_err(stopped)?;
    let shown = drawer.shown.of(photos);
    if !(drawer.shown.has(0) && drawer.shown.has(photos.len() - 1)) {
        // WHY: the first and last hold, so passing over one gives way to a photo that did not
        let shown = without(&video, &shown);
        return make((root, person), &shown, (options, music), cancel, report);
    }
    told(video, options.making(&shown), music)
}

/// How long each photo shows, and how long it melts into the next.
fn timing(options: &GrowOptions) -> Timing {
    let seconds = options.pace.seconds();
    Timing { seconds, fade: if options.blend { seconds / 2.0 } else { 0.0 } }
}

/// Draws the photo of each slide, keeping the last one drawn for the
/// slides that hold it.
struct Drawer<'a> {
    root: &'a Path,
    photos: &'a [Grown],
    options: &'a GrowOptions,
    detector: Option<Detector>,
    slides: Vec<usize>,
    last: Mutex<Option<(usize, Option<Card>)>>,
    shown: Shown,
}

impl<'a> Drawer<'a> {
    fn new(root: &'a Path, photos: &'a [Grown], options: &'a GrowOptions) -> Self {
        let (detector, slides) = (Detector::new().ok(), slides(photos.len(), options.pace));
        let (last, shown) = (Mutex::default(), Shown::default());
        Self { root, photos, options, detector, slides, last, shown }
    }

    fn draw(&self, at: usize) -> Option<Card> {
        let photo = *self.slides.get(at)?;
        let mut last = self.last.lock().ok()?;
        if let Some((drawn, card)) = last.as_ref()
            && *drawn == photo
        {
            return card.clone();
        }
        let grown = self.photos.get(photo)?;
        let card = drawn(self.root, grown, self.options, self.detector.as_ref());
        let card = self.shown.noted(photo, card);
        *last = Some((photo, card.clone()));
        card
    }
}

/// A name with nothing a file name cannot hold.
fn file_safe(name: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c })
        .collect();
    let kept = kept.trim().trim_matches('.').trim();
    if kept.is_empty() { "Someone".to_owned() } else { kept.to_owned() }
}

/// The photo as a frame with the person's eyes in their place, and the
/// month and year if wanted; none if it cannot be read or the face was
/// cropped away.
fn drawn(
    root: &Path,
    grown: &Grown,
    options: &GrowOptions,
    detector: Option<&Detector>,
) -> Option<Card> {
    let (width, height) = options.size.pixels();
    let apart = EYES_APART * f64::from(width.min(height));
    let photo = load(root, &grown.item, read_side(grown.face, apart, width.max(height)))?;
    let face = placed(grown.face, (&grown.item.develop, grown.item.rotation.turns()), &photo)?;
    let pose = detector.and_then(|detector| eyes(detector, &photo, face));
    let mut frame = aligned(&photo, pose.unwrap_or_else(|| Pose::boxed(face)), (width, height));
    if options.dates && !grown.when.is_empty() {
        let text = grown.when.clone();
        watermark::stamp(&mut frame, &Watermark { text, corner: Corner::BottomLeft });
    }
    let pixels = DynamicImage::ImageRgba8(frame).into_rgb8().into_raw();
    Some(Card { pixels, width, height, zoom: None })
}

/// How large to read a photo for its face's eyes to come out `apart`
/// pixels apart without being enlarged, within reason.
fn read_side(face: Area, apart: f64, frame: u32) -> u32 {
    let share = face.fractions()[2].max(0.01);
    let side = apart / (BOX_EYES.2 * share);
    let side =
        if side.is_finite() && side < f64::from(LARGEST) { whole_u32(side) } else { LARGEST };
    side.clamp(frame.min(LARGEST), LARGEST)
}

/// A face's box on the photo as read, with its edits and turn: its middle
/// and size in pixels. None if the edits cropped its middle away.
fn placed(face: Area, (develop, turns): (&Develop, u8), photo: &RgbaImage) -> Option<[f64; 4]> {
    let (width, height) = (f64::from(photo.width()), f64::from(photo.height()));
    let developed = if turns % 2 == 1 { (height, width) } else { (width, height) };
    let camera = develop.camera_shape(developed.0, developed.1);
    let [across, down, wide, tall] = face.fractions();
    let at = |(left, up): (f64, f64)| {
        let placed =
            develop.place_point((wide.mul_add(left, across), tall.mul_add(up, down)), camera);
        let (x, y) = Rotation::quarter_turns(turns).turn_point(placed);
        (x * width, y * height)
    };
    let (x, y) = at((0.0, 0.0));
    if !(0.0..=width).contains(&x) || !(0.0..=height).contains(&y) {
        return None;
    }
    let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(at);
    let span = |pick: fn(&(f64, f64)) -> f64| {
        let values = corners.iter().map(pick);
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    };
    Some([x, y, span(|c| c.0), span(|c| c.1)])
}

/// Where a face's eyes are on a photo: the point between them, how far
/// apart they are, in pixels, and how much the line through them leans,
/// in radians, clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    between: (f64, f64),
    apart: f64,
    lean: f64,
}

impl Pose {
    /// From the person's right eye, on the picture's left, and their left.
    fn eyes([rx, ry]: [f64; 2], [lx, ly]: [f64; 2]) -> Option<Self> {
        let (dx, dy) = (lx - rx, ly - ry);
        let apart = dx.hypot(dy);
        let lean = dy.atan2(dx);
        let between = (rx.midpoint(lx), ry.midpoint(ly));
        (apart > 1.0 && lean.abs() <= MOST_LEAN).then_some(Self { between, apart, lean })
    }

    /// Where the eyes most likely are in a face's box.
    fn boxed([x, y, width, height]: [f64; 4]) -> Self {
        let between = (width.mul_add(BOX_EYES.0, x), height.mul_add(BOX_EYES.1, y));
        Self { between, apart: (width * BOX_EYES.2).max(1.0), lean: 0.0 }
    }
}

/// The eyes of the face the detector finds nearest the marked box, looked
/// for on the part of the photo around it.
fn eyes(detector: &Detector, photo: &RgbaImage, [x, y, width, height]: [f64; 4]) -> Option<Pose> {
    let reach = width.max(height) * 1.5;
    let (photo_w, photo_h) = (f64::from(photo.width()), f64::from(photo.height()));
    let (left, top) = ((x - reach).max(0.0).floor(), (y - reach).max(0.0).floor());
    let (right, bottom) = ((x + reach).min(photo_w), (y + reach).min(photo_h));
    let (across, down) = (whole_u32(right - left), whole_u32(bottom - top));
    let part = imageops::crop_imm(photo, whole_u32(left), whole_u32(top), across, down);
    let part = DynamicImage::ImageRgba8(part.to_image()).into_rgb8();
    let found = detector.find(&part).ok()?;
    let near = |face: &&Found| {
        let [fx, fy, fw, fh] = face.rect.map(f64::from);
        let off = (fw.mul_add(0.5, fx) + left - x).hypot(fh.mul_add(0.5, fy) + top - y);
        (0.5..2.0).contains(&(fw / width)) && off < width
    };
    let face = found.iter().filter(near).max_by(|a, b| a.score.total_cmp(&b.score))?;
    let at = |[mx, my]: [f32; 2]| [f64::from(mx) + left, f64::from(my) + top];
    Pose::eyes(at(face.marks[0]), at(face.marks[1]))
}

/// The frame of `size` with the eyes where they go, level and as far
/// apart as wanted; black where the photo does not reach.
fn aligned(photo: &RgbaImage, pose: Pose, (width, height): (u32, u32)) -> RgbaImage {
    let wanted = EYES_APART * f64::from(width.min(height));
    let (photo, pose) = steadied(photo, pose, wanted);
    let scale = pose.apart / wanted;
    let target = (EYES_AT.0 * f64::from(width), EYES_AT.1 * f64::from(height));
    let (sin, cos) = pose.lean.sin_cos();
    let mut frame = RgbaImage::new(width, height);
    let row_bytes = 4 * index(width);
    frame.as_mut().par_chunks_mut(row_bytes).enumerate().for_each(|(row, pixels)| {
        let dy = (row_f64(row) + 0.5 - target.1) * scale;
        for (column, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let dx = (row_f64(column) + 0.5 - target.0) * scale;
            let x = dx.mul_add(cos, -(dy * sin)) + pose.between.0;
            let y = dx.mul_add(sin, dy * cos) + pose.between.1;
            *pixel = sample(&photo, (x, y)).0;
        }
    });
    frame
}

/// The photo shrunk first when its eyes are much further apart than
/// wanted, so the frame does not shimmer, with where they are then.
fn steadied(photo: &RgbaImage, pose: Pose, wanted: f64) -> (Cow<'_, RgbaImage>, Pose) {
    let by = wanted / pose.apart;
    if by >= 0.8 {
        return (Cow::Borrowed(photo), pose);
    }
    let small = sin_imaging::scale::resized_rgba(
        photo,
        sized(photo.width(), by),
        sized(photo.height(), by),
    );
    let between = (pose.between.0 * by, pose.between.1 * by);
    (Cow::Owned(small), Pose { between, apart: wanted, ..pose })
}

/// The photo's colour at a point, mixed from the four pixels around it;
/// black outside it.
fn sample(photo: &RgbaImage, (x, y): (f64, f64)) -> Rgba<u8> {
    let (width, height) = (f64::from(photo.width()), f64::from(photo.height()));
    if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
        return Rgba([0, 0, 0, 255]);
    }
    let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
    let (left, top) = (x.floor(), y.floor());
    let (along, below) = (x - left, y - top);
    let (x0, y0) = (whole_u32(left), whole_u32(top));
    let (x1, y1) = ((x0 + 1).min(photo.width() - 1), (y0 + 1).min(photo.height() - 1));
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| photo.get_pixel(x, y).0);
    let (across, down) = (1.0 - along, 1.0 - below);
    mixed(corners, [across * down, along * down, across * below, along * below])
}

/// Four colours mixed by their shares, opaque.
fn mixed(corners: [[u8; 4]; 4], shares: [f64; 4]) -> Rgba<u8> {
    let mut mixed = [0, 0, 0, 255];
    for (channel, value) in mixed.iter_mut().enumerate().take(3) {
        let parts = corners.iter().zip(shares);
        *value = byte(
            parts
                .map(|(corner, share)| corner.get(channel).copied().map_or(0.0, f64::from) * share)
                .sum(),
        );
    }
    Rgba(mixed)
}

fn byte(value: f64) -> u8 {
    u8::saturating_from(value.round().clamp(0.0, 255.0))
}

fn whole(value: f64) -> usize {
    usize::saturating_from(value)
}

fn whole_u32(value: f64) -> u32 {
    u32::saturating_from(value)
}

fn sized(side: u32, by: f64) -> u32 {
    whole_u32((f64::from(side) * by).round()).max(1)
}

fn row_f64(value: usize) -> f64 {
    f64::nearest_from(value)
}

fn index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests;
