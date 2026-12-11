//! Bracketed exposures merged into one photo.
//!
//! The same scene taken at several exposures is shifted into line and
//! fused part by part by how well exposed, saturated and detailed each
//! photo is there (exposure fusion, after Mertens, Kautz and Van Reeth).
//! No camera curve is worked out and nothing is tone mapped: what is fused
//! is already fit to show.

mod align;
mod fuse;

use std::fs;
use std::path::Path;

use image::{GrayImage, Luma};
use rayon::prelude::*;
use sin_catalog::Rotation;
use sin_engine::Cancel;

use crate::made::{Deep, Origin};
use crate::picture::{decode, rotated};

/// The fewest photos merged at once.
pub const FEWEST: usize = 2;
/// The most photos merged at once.
pub const MOST: usize = 9;
/// What the merged photo's name says it is.
pub const WHAT: &str = "HDR";
/// Photos read at once, so that memory holds no more of them than this.
const AT_ONCE: usize = 3;

/// A photo to merge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeItem {
    pub rotation: Rotation,
    /// The photo, and what the merged photo keeps of it if it is the one
    /// the others are lined up with.
    pub origin: Origin,
}

/// The merged picture, and which photo the others were lined up with.
#[derive(Debug)]
pub struct Merged {
    pub picture: Deep,
    pub reference: usize,
}

/// One photo seen in grey, to line it up and to find the middle exposure.
struct Look {
    grey: GrayImage,
    brightness: f64,
}

/// The part of the reference photo every photo covers once shifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Window {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// What a merge is of, and whom it tells how far it has got.
struct Run<'a> {
    root: &'a Path,
    items: &'a [MergeItem],
    cancel: &'a Cancel,
    report: &'a (dyn Fn(usize) + Sync),
}

/// Merges the photos, reporting each step done of twice their number:
/// each is read once to line them up and again to fuse it. The photo of
/// middle brightness is the one the others are lined up with.
pub fn merge(
    root: &Path,
    items: &[MergeItem],
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<Merged, String> {
    if items.len() < FEWEST {
        return Err("Choose two or more photos to merge.".to_owned());
    }
    let run = Run { root, items, cancel, report };
    let looks = look(&run)?;
    let size = same_size(&looks)?;
    let reference = middle(&looks);
    let greys: Vec<&GrayImage> = looks.iter().map(|look| &look.grey).collect();
    let shifts = align::shifts(&greys, reference);
    drop(looks);
    let window = window(size, &shifts).ok_or("The photos are too far out of line to merge.")?;
    let picture = fuse_all(&run, &shifts, window)?;
    Ok(Merged { picture, reference })
}

/// Each photo in grey, read a few at a time.
fn look(run: &Run<'_>) -> Result<Vec<Look>, String> {
    let mut looks = Vec::with_capacity(run.items.len());
    for chunk in run.items.chunks(AT_ONCE) {
        stopped(run.cancel)?;
        let read: Vec<Result<Look, String>> = chunk
            .par_iter()
            .map(|item| read(run.root, item).map(|picture| seen(&picture)))
            .collect();
        for look in read {
            looks.push(look?);
            (run.report)(looks.len());
        }
    }
    Ok(looks)
}

/// The photo, turned as it is shown, at 16 bits.
fn read(root: &Path, item: &MergeItem) -> Result<Deep, String> {
    let relative = &item.origin.relative;
    let unread = || format!("{} could not be read.", relative.display());
    let path = root.join(relative);
    let bytes = fs::read(&path).map_err(|_| unread())?;
    let picture = decode(&bytes, &path).ok_or_else(unread)?;
    Ok(rotated(picture, item.rotation).into_rgb16())
}

/// The photo's grey, at 8 bits, and how bright it is on the whole.
fn seen(picture: &Deep) -> Look {
    let grey = GrayImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b] = picture.get_pixel(x, y).0.map(u32::from);
        let luma = (r * 54 + g * 183 + b * 19) >> 16;
        Luma([u8::try_from(luma).unwrap_or(u8::MAX)])
    });
    let sum: u64 = grey.as_raw().par_iter().map(|&value| u64::from(value)).sum();
    let count = grey.as_raw().len().max(1);
    Look { grey, brightness: ratio(sum, count) }
}

/// The photos' size, if they all have the same one.
fn same_size(looks: &[Look]) -> Result<(u32, u32), String> {
    let sizes: Vec<(u32, u32)> = looks.iter().map(|look| look.grey.dimensions()).collect();
    match sizes.split_first() {
        Some((&first, rest)) if rest.iter().all(|&size| size == first) => Ok(first),
        _ => Err("The photos are not all the same size, so they cannot be merged.".to_owned()),
    }
}

/// The photo of middle brightness.
fn middle(looks: &[Look]) -> usize {
    let mut order: Vec<usize> = (0..looks.len()).collect();
    order.sort_by(|&a, &b| looks[a].brightness.total_cmp(&looks[b].brightness));
    order[order.len() / 2]
}

/// Where every shifted photo covers the reference: a photo shifted by
/// `(dx, dy)` shows at `(x + dx, y + dy)` what the reference shows at
/// `(x, y)`.
fn window((width, height): (u32, u32), shifts: &[(i32, i32)]) -> Option<Window> {
    let span = |length: u32, moves: &mut dyn Iterator<Item = i32>| {
        let length = i64::from(length);
        let (low, high) = moves.fold((0, length), |(low, high), shift| {
            let shift = i64::from(shift);
            (low.max(-shift), high.min(length - shift))
        });
        Some((u32::try_from(low).ok()?, u32::try_from(high - low).ok().filter(|&n| n > 0)?))
    };
    let (x, width) = span(width, &mut shifts.iter().map(|shift| shift.0))?;
    let (y, height) = span(height, &mut shifts.iter().map(|shift| shift.1))?;
    Some(Window { x, y, width, height })
}

/// Each photo read again and fused, shifted into line and cut to the
/// window.
fn fuse_all(run: &Run<'_>, shifts: &[(i32, i32)], window: Window) -> Result<Deep, String> {
    let mut blend = fuse::Blend::new(window.width, window.height);
    for (done, (item, &(dx, dy))) in run.items.iter().zip(shifts).enumerate() {
        stopped(run.cancel)?;
        let picture = read(run.root, item)?;
        let x = window.x.checked_add_signed(dx).ok_or("The photos are out of line.")?;
        let y = window.y.checked_add_signed(dy).ok_or("The photos are out of line.")?;
        blend.add(&picture, (x, y));
        (run.report)(run.items.len() + done + 1);
    }
    Ok(blend.finish())
}

fn stopped(cancel: &Cancel) -> Result<(), String> {
    if cancel.is_requested() { Err("Stopped merging the photos.".to_owned()) } else { Ok(()) }
}

/// `sum / count`, for an average.
#[expect(clippy::cast_precision_loss, reason = "an average needs no more than f64 keeps")]
fn ratio(sum: u64, count: usize) -> f64 {
    sum as f64 / count as f64
}

#[cfg(test)]
mod tests;
