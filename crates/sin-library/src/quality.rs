//! How sharp each photo is and whether eyes in it are shut, to help
//! choose which photos to keep.
//!
//! Each photo is judged once and the answer is remembered by content
//! hash in the cache, so a moved or renamed photo is not judged again.
//! Nothing goes into the sidecars: it is the computer's judgement, not
//! the user's.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::imageops;
use image::{DynamicImage, GrayImage};
use rayon::prelude::*;
use sin_catalog::Quality;
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_faces::{Detector, eyes_open};

use crate::files::replace;
use crate::picture::base;
use sin_cast::SaturatingFrom;

/// Photos are judged at this size: the size faces are found at.
const JUDGING_SIDE: u32 = 1600;
/// Sharpness is measured at this size, so a photo's own size does not
/// change it, and a photo that looks sharp on a screen is sharp.
const SHARPNESS_SIDE: u32 = 1024;
/// The picture is split into this many parts across and down, and the
/// sharpness is that of the sharpest parts.
const PARTS: u32 = 8;

/// Every photo judged so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Qualities {
    known: HashMap<ContentHash, Quality>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("quality.tsv")
}

impl Qualities {
    /// One line per photo: its content hash, its sharpness, the faces
    /// judged and how many of them have their eyes shut.
    pub fn load(cache: &Path) -> Self {
        let text = fs::read_to_string(file(cache)).unwrap_or_default();
        Self { known: text.lines().filter_map(parse_line).collect() }
    }

    /// Writes the judgements made so far into the cache folder.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let lines = self.known.iter().map(|(content, quality)| {
            let Quality { sharpness, faces, eyes_closed } = quality;
            format!("{content}\t{sharpness}\t{faces}\t{eyes_closed}\n")
        });
        replace(&file(cache), lines.collect::<String>().as_bytes())
    }

    /// How the photo with this content was judged, if it was.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<Quality> {
        self.known.get(&content).copied()
    }

    /// Whether the photo with this content has yet to be judged.
    #[must_use]
    pub fn needs(&self, content: ContentHash) -> bool {
        !self.known.contains_key(&content)
    }

    /// Adds how some photos were judged, replacing what was known of them.
    pub fn extend(&mut self, judged: impl IntoIterator<Item = (ContentHash, Quality)>) {
        self.known.extend(judged);
    }

    /// How many photos have been judged.
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no photo has been judged.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

fn parse_line(line: &str) -> Option<(ContentHash, Quality)> {
    let mut fields = line.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    let sharpness = fields.next()?.parse().ok()?;
    let faces = fields.next()?.parse().ok()?;
    let eyes_closed = fields.next()?.parse().ok()?;
    Some((content, Quality { sharpness, faces, eyes_closed }))
}

/// Judges each photo. Photos that cannot be opened are left out, so a
/// later run tries them again.
///
/// # Errors
///
/// Fails when the face model cannot be loaded or the work is stopped.
pub fn judge(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, Quality)>, String> {
    let detector = Detector::new().map_err(|error| error.to_string())?;
    let done = AtomicUsize::new(0);
    let judged: Vec<Option<(ContentHash, Quality)>> = photos
        .par_iter()
        .map(|(relative, content)| {
            if cancel.is_requested() {
                return Err("Stopped looking for blurry photos and shut eyes.".to_owned());
            }
            let quality = base(root, relative, JUDGING_SIDE).map(|p| quality(&detector, &p));
            report(done.fetch_add(1, Ordering::Relaxed) + 1, photos.len());
            Ok(quality.map(|quality| (*content, quality)))
        })
        .collect::<Result<_, _>>()?;
    Ok(judged.into_iter().flatten().collect())
}

/// How sharp one photo is and how many faces in it have their eyes shut.
#[must_use]
pub fn quality(detector: &Detector, picture: &DynamicImage) -> Quality {
    let colour = picture.to_rgb8();
    let found = detector.find(&colour).unwrap_or_default();
    let eyes: Vec<bool> = found.iter().filter_map(|face| eyes_open(&colour, face)).collect();
    let count = |faces: usize| u8::try_from(faces).unwrap_or(u8::MAX);
    Quality {
        sharpness: sharpness(&picture.to_luma8()),
        faces: count(eyes.len()),
        eyes_closed: count(eyes.iter().filter(|open| !**open).count()),
    }
}

/// How much fine detail the sharpest parts of the picture hold.
///
/// It is the typical strength of the Laplacian, the difference between
/// each pixel and the four beside it, in the second sharpest of 64 parts,
/// so one part of noise or a hot pixel does not make a photo sharp.
#[must_use]
pub fn sharpness(grey: &GrayImage) -> u16 {
    let grey = if grey.width().max(grey.height()) > SHARPNESS_SIDE {
        let (width, height) = fit(grey.width(), grey.height());
        imageops::thumbnail(grey, width, height)
    } else {
        grey.clone()
    };
    let mut parts = energies(&grey);
    parts.sort_by(|a, b| b.total_cmp(a));
    let second = parts.get(1).or_else(|| parts.first()).copied().unwrap_or(0.0);
    whole(second.sqrt())
}

/// The size that fits the sharpness side, keeping the shape.
fn fit(width: u32, height: u32) -> (u32, u32) {
    let longest = u64::from(width.max(height)).max(1);
    let scale = |side: u32| {
        let scaled = u64::from(side) * u64::from(SHARPNESS_SIDE) / longest;
        u32::try_from(scaled).unwrap_or(SHARPNESS_SIDE).max(1)
    };
    (scale(width), scale(height))
}

/// The mean square Laplacian in each part of the picture.
fn energies(grey: &GrayImage) -> Vec<f64> {
    let (width, height) = grey.dimensions();
    if width < 3 || height < 3 {
        return Vec::new();
    }
    let mut sums = vec![(0.0_f64, 0_u32); usize::saturating_from(PARTS * PARTS)];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let at = usize::try_from(y * PARTS / height * PARTS + x * PARTS / width);
            let Some(part) = sums.get_mut(at.unwrap_or_default()) else { continue };
            let laplacian = laplacian(grey, x, y);
            *part = (laplacian.mul_add(laplacian, part.0), part.1 + 1);
        }
    }
    let filled = sums.into_iter().filter(|&(_, count)| count > 0);
    filled.map(|(sum, count)| sum / f64::from(count)).collect()
}

/// Four times the pixel less the four beside it.
fn laplacian(grey: &GrayImage, x: u32, y: u32) -> f64 {
    let level = |x: u32, y: u32| f64::from(grey.get_pixel(x, y).0[0]);
    let around = level(x - 1, y) + level(x + 1, y) + level(x, y - 1) + level(x, y + 1);
    level(x, y).mul_add(4.0, -around)
}

fn whole(value: f64) -> u16 {
    u16::saturating_from(value.round().clamp(0.0, f64::from(u16::MAX)))
}

#[cfg(test)]
mod tests;
