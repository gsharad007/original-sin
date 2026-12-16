//! Where each photo sits among pictures and words, to search by
//! description.
//!
//! Each photo is looked at once, from its thumbnail, by the picture half
//! of CLIP, and its point is kept by content hash in the cache, so a
//! moved or renamed photo is not looked at again. A point is 512 numbers
//! of length one, kept as bytes with one scale each: about half a
//! kilobyte a photo.
//!
//! A point also earns the photo words such as "birthday" or "sunset",
//! from [`labels`], worked out once as the point is made.

mod labels;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::DynamicImage;
use rayon::prelude::*;
use sin_clip::Seer;
use sin_core::ContentHash;
use sin_engine::Cancel;

use crate::files::replace;
use crate::picture::thumbnail;
use labels::Subjects;
use sin_cast::{NearestFrom, SaturatingFrom};

/// The numbers in a point; CLIP's points have length one.
pub const WIDTH: usize = 512;
const MAGIC: &[u8; 8] = b"SINPTS1\n";
const RECORD: usize = 32 + 4 + WIDTH;
/// Photos looked at together, which is quicker than one by one.
const BATCH: usize = 8;
/// How alike two photos must be to the model to be near-duplicates.
///
/// Copies of ten real photos cropped by a tenth or darkened all came out
/// above it, mostly above 0.95; different photos, portraits of people
/// among them, came out at 0.80 or below.
pub const NEAR_DUPLICATE: f32 = 0.92;

/// A photo's point, as bytes and the scale that turns them back into
/// numbers, with the labels it earns.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    scale: f32,
    bytes: Vec<i8>,
    /// One bit for each label earned.
    labels: u32,
}

impl Point {
    /// The point for these numbers, each kept to within half a step of
    /// 127 between the largest and nothing.
    #[must_use]
    pub fn new(numbers: &[f32]) -> Self {
        Self::bare(numbers).labelled(&Subjects::kept())
    }

    /// The point for these numbers, earning nothing.
    fn bare(numbers: &[f32]) -> Self {
        let largest = numbers.iter().fold(0.0_f32, |top, n| top.max(n.abs()));
        let scale = if largest > 0.0 { largest / 127.0 } else { 1.0 };
        let bytes = numbers.iter().map(|n| byte(n / scale)).collect();
        Self { scale, bytes, labels: 0 }
    }

    /// The point with the labels it earns.
    fn labelled(mut self, subjects: &Subjects) -> Self {
        self.labels = subjects.earned(&self);
        self
    }

    /// The words for what the model sees in the photo, such as "sunset".
    pub fn labels(&self) -> impl Iterator<Item = &'static str> + use<> {
        labels::words(self.labels)
    }

    /// The point as kept: its scale, then its bytes.
    fn record(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.scale.to_le_bytes());
        out.extend(self.bytes.iter().map(|b| b.to_le_bytes()[0]));
    }

    /// The point kept as a scale and bytes, earning nothing.
    fn parse(record: &[u8]) -> Option<Self> {
        let (scale, bytes) = record.split_first_chunk::<4>()?;
        let scale = f32::from_le_bytes(*scale);
        let bytes = bytes.iter().map(|b| i8::from_le_bytes([*b])).collect();
        (scale.is_finite() && scale > 0.0).then_some(Self { scale, bytes, labels: 0 })
    }

    /// How alike two photos are to the model: the cosine of the angle
    /// between their points.
    #[must_use]
    pub fn alike(&self, other: &Self) -> f32 {
        let sum: i32 =
            self.bytes.iter().zip(&other.bytes).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum();
        exact(sum) * self.scale * other.scale
    }

    /// Whether the model sees the two photos as near-duplicates.
    #[must_use]
    pub fn near_duplicate(&self, other: &Self) -> bool {
        self.alike(other) >= NEAR_DUPLICATE
    }

    /// How alike this photo is to a description's point.
    #[must_use]
    pub fn likeness(&self, description: &[f32]) -> f32 {
        let sum: f32 = self.bytes.iter().zip(description).map(|(b, d)| f32::from(*b) * d).sum();
        sum * self.scale
    }
}

fn exact(sum: i32) -> f32 {
    f32::nearest_from(sum)
}

fn byte(value: f32) -> i8 {
    i8::saturating_from(value.round().clamp(-127.0, 127.0))
}

/// Every photo looked at so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Points {
    known: HashMap<ContentHash, Point>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("points.bin")
}

impl Points {
    /// The points kept in the cache, with the labels they earn; none if
    /// the file is missing or not this app's.
    #[must_use]
    pub fn load(cache: &Path) -> Self {
        let bytes = fs::read(file(cache)).unwrap_or_default();
        let Some(records) = bytes.strip_prefix(MAGIC) else { return Self::default() };
        let subjects = Subjects::kept();
        let records = records.as_chunks::<RECORD>().0.par_iter();
        let known = records.filter_map(|r| parse_record(r, &subjects)).collect();
        Self { known }
    }

    /// Writes the points of interest found so far into the cache folder.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity(MAGIC.len() + self.known.len() * RECORD);
        bytes.extend_from_slice(MAGIC);
        for (content, point) in &self.known {
            bytes.extend_from_slice(content.as_bytes());
            point.record(&mut bytes);
        }
        replace(&file(cache), &bytes)
    }

    /// The point of the photo with this content, if it was looked at.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<&Point> {
        self.known.get(&content)
    }

    /// Whether the photo with this content has yet to be looked at.
    #[must_use]
    pub fn needs(&self, content: ContentHash) -> bool {
        !self.known.contains_key(&content)
    }

    /// Adds the points of some photos, replacing what was known of them.
    pub fn extend(&mut self, found: impl IntoIterator<Item = (ContentHash, Point)>) {
        self.known.extend(found);
    }

    /// How many photos have been looked at.
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no photo has been looked at.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

fn parse_record(record: &[u8], subjects: &Subjects) -> Option<(ContentHash, Point)> {
    let (hash, rest) = record.split_first_chunk::<32>()?;
    Some((ContentHash::from_bytes(*hash), Point::parse(rest)?.labelled(subjects)))
}

/// Looks at each photo, from its thumbnail, made and kept in the cache if
/// it was not there. Photos that cannot be read are left out, so a later
/// run tries them again.
///
/// # Errors
///
/// Fails when the work is stopped.
pub fn find_points(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    (seer, cache): (&Seer, Option<&Path>),
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, Point)>, String> {
    let done = AtomicUsize::new(0);
    let found: Vec<Vec<(ContentHash, Point)>> = photos
        .par_chunks(BATCH)
        .map(|batch| {
            if cancel.is_requested() {
                return Err("Stopped looking at photos.".to_owned());
            }
            let points = look(root, batch, (seer, cache));
            report(done.fetch_add(batch.len(), Ordering::Relaxed) + batch.len(), photos.len());
            Ok(points)
        })
        .collect::<Result<_, _>>()?;
    Ok(found.into_iter().flatten().collect())
}

/// The points of the photos in a batch whose thumbnails can be had.
fn look(
    root: &Path,
    batch: &[(PathBuf, ContentHash)],
    (seer, cache): (&Seer, Option<&Path>),
) -> Vec<(ContentHash, Point)> {
    let (contents, pictures): (Vec<ContentHash>, Vec<_>) = batch
        .iter()
        .filter_map(|(relative, content)| {
            let small = thumbnail(root, relative, *content, cache)?;
            Some((*content, DynamicImage::ImageRgba8(small).to_rgb8()))
        })
        .unzip();
    let looked = seer.see(&pictures);
    let subjects = Subjects::kept();
    let point = |numbers: Vec<f32>| Point::bare(&numbers).labelled(&subjects);
    contents.into_iter().zip(looked).map(|(content, numbers)| (content, point(numbers))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASTRONAUT: &[u8] = include_bytes!("../../sin-faces/tests/fixtures/astronaut.jpg");

    fn unit(numbers: &[f32]) -> Vec<f32> {
        let length = numbers.iter().map(|n| n * n).sum::<f32>().sqrt();
        numbers.iter().map(|n| n / length).collect()
    }

    #[test]
    fn points_keep_their_likeness_closely() {
        let wave = |step: usize, period: usize| -> Vec<f32> {
            let at = |n: usize| f32::from(u8::try_from(n * step % period).unwrap_or(0));
            unit(&(0..WIDTH).map(|n| at(n) - 5.0).collect::<Vec<_>>())
        };
        let (a, b) = (wave(7, 13), wave(5, 11));
        let exact: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        let kept = Point::new(&a);
        assert!((kept.likeness(&b) - exact).abs() < 0.01, "{} against {exact}", kept.likeness(&b));
        assert!((kept.likeness(&a) - 1.0).abs() < 0.01);
        assert_eq!(Point::new(&[0.0; 4]).likeness(&[1.0; 4]), 0.0);
        assert!((kept.alike(&Point::new(&b)) - exact).abs() < 0.01);
    }

    #[test]
    fn near_duplicates_are_points_close_together() {
        let mut near = vec![1.0; WIDTH];
        near[0] += 3.0;
        let far: Vec<f32> = (0..WIDTH).map(|n| if n % 2 == 0 { 1.0 } else { -1.0 }).collect();
        let [one, two, three] = [vec![1.0; WIDTH], near, far].map(|n| Point::new(&unit(&n)));
        assert!(one.near_duplicate(&two) && two.near_duplicate(&one));
        assert!(!one.near_duplicate(&three));
    }

    #[test]
    fn points_are_kept_in_the_cache() {
        let cache = tempfile::tempdir().expect("temp");
        let mut points = Points::default();
        let (one, two) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
        assert!(points.is_empty() && points.needs(one));
        let numbers = unit(&[3.0; WIDTH]);
        points.extend([(one, Point::new(&numbers)), (two, Point::new(&unit(&[-1.0; WIDTH])))]);
        points.save(cache.path()).expect("saved");
        let loaded = Points::load(cache.path());
        assert_eq!(loaded, points);
        assert_eq!(loaded.len(), 2);
        assert!(!loaded.needs(two));
        assert!(loaded.get(one).is_some_and(|p| (p.likeness(&numbers) - 1.0).abs() < 0.01));
    }

    #[test]
    fn a_foreign_or_broken_file_holds_no_points() {
        let cache = tempfile::tempdir().expect("temp");
        fs::write(file(cache.path()), b"someone else's file").expect("write");
        assert!(Points::load(cache.path()).is_empty());
        let mut broken = MAGIC.to_vec();
        broken.extend([0; RECORD]);
        fs::write(file(cache.path()), broken).expect("write");
        assert!(Points::load(cache.path()).is_empty(), "a scale of nothing is not a point");
    }

    /// With the real model, when `SIN_CLIP_MODEL` names its file.
    #[test]
    fn photos_are_looked_at_from_their_thumbnails() {
        let Some(model) = std::env::var_os("SIN_CLIP_MODEL") else { return };
        let seer = Seer::open(Path::new(&model)).expect("loads");
        let (root, cache) =
            (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
        fs::write(root.path().join("a.jpg"), ASTRONAUT).expect("photo");
        let (content, gone) = (ContentHash::from_bytes([7; 32]), ContentHash::from_bytes([8; 32]));
        let photos = vec![("a.jpg".into(), content), ("gone.jpg".into(), gone)];
        let cached = (&seer, Some(cache.path()));
        let found = find_points(root.path(), &photos, cached, &Cancel::default(), &|_, _| {});
        let found = found.expect("looked at");
        assert_eq!(found.len(), 1, "the missing photo is left for next time");
        let alone = seer.see(&[image::load_from_memory(ASTRONAUT).expect("photo").to_rgb8()]);
        assert!(found[0].1.likeness(&alone[0]) > 0.9, "the thumbnail looks like the photo");
        let cancel = Cancel::default();
        cancel.request();
        assert!(find_points(root.path(), &photos, (&seer, None), &cancel, &|_, _| {}).is_err());
    }
}
