//! Panoramas stitched from photos taken turning the camera from one spot.
//!
//! Each photo is read small and drawn onto a cylinder around the camera,
//! where turning only slides it. Corners are matched between every pair,
//! the pairs that overlap are lined up, and all are placed together on the
//! cylinder of the photo that overlaps most. Their light is evened out,
//! the largest rectangle they all cover is kept, and each photo is read
//! again at full size and blended in.

mod crop;
mod exposure;
mod features;
mod fit;
mod layout;
mod lens;
mod patch;
mod render;

use std::path::Path;

use image::imageops;
use rayon::prelude::*;
use sin_catalog::{Making, Rotation};
use sin_engine::Cancel;

use self::crop::Laid;
use self::exposure::Placed;
use self::fit::Link;
use self::lens::Lens;
use self::render::{Drawing, Plan};
use sin_cast::pixel_count;
use sin_output::made::{self, Deep, Source};

/// The fewest photos stitched at once.
pub const FEWEST: usize = 2;
/// The most photos stitched at once.
pub const MOST: usize = 16;
/// What the panorama's name says it is.
pub const WHAT: &str = "Panorama";
/// The longer side of the small photos lined up.
const SMALL: u32 = 1000;
/// The most pixels in a panorama; a larger one is made smaller to fit.
const MOST_PIXELS: f64 = 40_000_000.0;
/// Photos read at once, so that memory holds no more of them than this.
const AT_ONCE: usize = 3;

/// The panorama, and which photo the others were placed against.
#[derive(Debug)]
pub struct Stitched {
    /// The panorama.
    pub picture: Deep,
    /// Which of the photos, by its place in the list given, the others were
    /// placed against.
    pub reference: usize,
}

impl Stitched {
    /// How it was made of these photos.
    #[must_use]
    pub fn making(&self, sources: &[Source]) -> Making {
        made::of_all(WHAT, sources, self.reference)
    }
}

/// One photo, small, as it was first read.
struct Look {
    small: Deep,
    /// Its size as read.
    full: (u32, u32),
    /// The focal length in 35 mm terms, if the photo says.
    full_frame: Option<f64>,
}

/// How the photos lie on the panorama.
struct Arrangement {
    /// Whether every photo was turned a quarter, to stitch a column.
    turned: bool,
    smalls: Vec<Deep>,
    laid: Vec<Laid>,
    anchor: usize,
    /// How much larger the anchor is as read than small.
    enlarged: f64,
    links: Vec<Link>,
}

/// What is stitched, and whom it tells how far it has got.
struct Run<'a> {
    root: &'a Path,
    sources: &'a [Source],
    cancel: &'a Cancel,
    report: &'a (dyn Fn(usize) + Sync),
}

/// Stitches the photos, reporting each step done of twice their number:
/// each is read once to line them up and again to draw it.
///
/// # Errors
///
/// When there are too few photos, one cannot be read or overlaps none of
/// the others, the photos cover no rectangle, or the stitching is stopped.
pub fn stitch(
    root: &Path,
    sources: &[Source],
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<Stitched, String> {
    if sources.len() < FEWEST {
        return Err("Choose two or more photos to stitch.".to_owned());
    }
    let run = Run { root, sources, cancel, report };
    let looks = look(&run)?;
    stopped(cancel)?;
    let arrangement = arranged(&run, &looks)?;
    drop(looks);
    let plan = plan(&arrangement)?;
    let picture = draw(&run, &arrangement, &plan)?;
    let picture = if arrangement.turned { imageops::rotate270(&picture) } else { picture };
    Ok(Stitched { picture, reference: arrangement.anchor })
}

/// Each photo, small, read a few at a time.
fn look(run: &Run<'_>) -> Result<Vec<Look>, String> {
    let mut looks = Vec::with_capacity(run.sources.len());
    for chunk in run.sources.chunks(AT_ONCE) {
        stopped(run.cancel)?;
        let read: Vec<Result<Look, String>> =
            chunk.par_iter().map(|source| looked(run.root, source)).collect();
        for look in read {
            looks.push(look?);
            (run.report)(looks.len());
        }
    }
    Ok(looks)
}

fn looked(root: &Path, source: &Source) -> Result<Look, String> {
    let picture = made::read(root, source)?;
    let bytes = std::fs::read(root.join(&source.origin.relative)).unwrap_or_default();
    let full_frame = lens::full_frame(&bytes, picture.dimensions());
    Ok(Look { full: picture.dimensions(), small: small(picture), full_frame })
}

/// The picture with its longer side no more than [`SMALL`].
fn small(picture: Deep) -> Deep {
    let (width, height) = picture.dimensions();
    let longer = width.max(height);
    if longer <= SMALL {
        return picture;
    }
    let shrink = |side: u32| {
        u32::try_from(u64::from(side) * u64::from(SMALL) / u64::from(longer)).unwrap_or(1).max(1)
    };
    imageops::resize(&picture, shrink(width), shrink(height), imageops::FilterType::Triangle)
}

/// The photos lined up as a row, or turned and lined up as a column when
/// they rise more than they spread.
fn arranged(run: &Run<'_>, looks: &[Look]) -> Result<Arrangement, String> {
    let row = arrangement(run, looks, false);
    let upright = row.as_ref().map_or(true, |row| rises(&row.laid));
    if upright && let Ok(column) = arrangement(run, looks, true) {
        return Ok(column);
    }
    row
}

/// Whether the photos' middles spread more up and down than across.
fn rises(laid: &[Laid]) -> bool {
    let middles: Vec<(f64, f64)> = laid.iter().map(|laid| laid.place.apply((0.0, 0.0))).collect();
    let spread = |pick: fn(&(f64, f64)) -> f64| {
        let values = middles.iter().map(pick);
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    };
    spread(|m| m.1) > spread(|m| m.0)
}

/// The photos lined up, each turned a quarter first if `turned`.
fn arrangement(run: &Run<'_>, looks: &[Look], turned: bool) -> Result<Arrangement, String> {
    let (smalls, lenses) = small_views(looks, turned);
    let links = links(&smalls, &lenses);
    let (anchor, places) =
        layout::layout(looks.len(), &links).map_err(|alone| apart(run, alone))?;
    let laid = lenses.into_iter().zip(places).map(|(lens, place)| Laid { lens, place }).collect();
    let (Some(look), Some(small)) = (looks.get(anchor), smalls.get(anchor)) else {
        return Err(UNPLACED.to_owned());
    };
    let (wide, high) = look.full;
    let enlarged = f64::from(if turned { high } else { wide }) / f64::from(small.width());
    Ok(Arrangement { turned, smalls, laid, anchor, enlarged, links })
}

/// Each photo small, turned a quarter first if `turned`, with its lens.
fn small_views(looks: &[Look], turned: bool) -> (Vec<Deep>, Vec<Lens>) {
    let smalls: Vec<Deep> = looks
        .iter()
        .map(|look| if turned { imageops::rotate90(&look.small) } else { look.small.clone() })
        .collect();
    let lenses = smalls
        .iter()
        .zip(looks)
        .map(|(small, look)| Lens::new(small.dimensions(), look.full_frame))
        .collect();
    (smalls, lenses)
}

/// Why the photo at `alone` keeps the panorama from being stitched.
fn apart(run: &Run<'_>, alone: usize) -> String {
    let name = run.sources.get(alone).map(|source| source.origin.relative.display().to_string());
    format!("{} does not overlap the others enough to be stitched.", name.unwrap_or_default())
}

/// Why a panorama fails when its photos could not be laid out.
const UNPLACED: &str = "The photos could not be laid out as a panorama.";

/// Every pair of photos that overlap, and how they lie against each other.
fn links(smalls: &[Deep], lenses: &[Lens]) -> Vec<Link> {
    let found: Vec<Vec<features::Feature>> = smalls
        .par_iter()
        .zip(lenses)
        .map(|(small, lens)| features::features(small, *lens))
        .collect();
    let pairs: Vec<(usize, usize)> = (0..smalls.len())
        .flat_map(|from| (from + 1..smalls.len()).map(move |to| (from, to)))
        .collect();
    pairs
        .par_iter()
        .filter_map(|&(from, to)| fit::link(from, to, found.get(from)?, found.get(to)?))
        .collect()
}

/// How the panorama is drawn: its light evened out, cut to what all
/// cover, and its size.
fn plan(arrangement: &Arrangement) -> Result<Plan, String> {
    let placed: Vec<Placed<'_>> = (arrangement.smalls.iter().zip(&arrangement.laid))
        .map(|(picture, laid)| Placed { picture, lens: laid.lens, place: laid.place })
        .collect();
    let gains = exposure::gains(&placed, arrangement.anchor, &arrangement.links);
    let area =
        crop::covered(&arrangement.laid).ok_or("The photos do not line up into a panorama.")?;
    let (width, height) = (f64::from(area.width), f64::from(area.height));
    let scale = arrangement.enlarged.min((MOST_PIXELS / (width * height)).sqrt());
    let size = (pixel_count(width * scale), pixel_count(height * scale));
    Ok(Plan { laid: arrangement.laid.clone(), gains, area, scale, size })
}

/// The panorama drawn: each photo read again and blended in.
fn draw(run: &Run<'_>, arrangement: &Arrangement, plan: &Plan) -> Result<Deep, String> {
    let mut drawing = Drawing::new(plan);
    let turn = Rotation::quarter_turns(u8::from(arrangement.turned));
    for (photo, source) in run.sources.iter().enumerate() {
        stopped(run.cancel)?;
        let source = Source { rotation: source.rotation.then(turn), ..source.clone() };
        drawing.add(photo, &made::read(run.root, &source)?);
        (run.report)(run.sources.len() + photo + 1);
    }
    Ok(drawing.finish())
}

fn stopped(cancel: &Cancel) -> Result<(), String> {
    if cancel.is_requested() { Err("Stopped stitching the panorama.".to_owned()) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
