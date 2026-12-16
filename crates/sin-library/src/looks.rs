//! Look-alike hashes for finding similar photos, worked out from thumbnails
//! and remembered by content hash.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::{ContentHash, VisualHash};
use sin_engine::{Cancel, Cancelled};

use crate::files::replace;
use crate::picture::{looks_of, thumbnail};

/// The visual hash of each photo looked at, by its content, kept in the
/// cache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    known: HashMap<ContentHash, VisualHash>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("looks.tsv")
}

impl Looks {
    /// The hashes saved in `cache`; none if there are none or they cannot be
    /// read.
    #[must_use]
    pub fn load(cache: &Path) -> Self {
        let text = fs::read_to_string(file(cache)).unwrap_or_default();
        let known = text
            .lines()
            .filter_map(|line| {
                let (content, bits) = line.split_once('\t')?;
                Some((
                    ContentHash::parse_hex(content)?,
                    VisualHash::from_bits(u64::from_str_radix(bits, 16).ok()?),
                ))
            })
            .collect();
        Self { known }
    }

    /// Writes the hashes worked out so far into the cache folder.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let text = self
            .known
            .iter()
            .try_fold(String::new(), |mut out, (content, looks)| {
                writeln!(out, "{content}\t{:016x}", looks.bits()).map(|()| out)
            })
            .map_err(std::io::Error::other)?;
        replace(&file(cache), text.as_bytes())
    }

    /// The visual hash of the photo with this content, if it was looked at.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<VisualHash> {
        self.known.get(&content).copied()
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

    /// Adds the hashes of some photos, replacing what was known of them.
    pub fn extend(&mut self, found: impl IntoIterator<Item = (ContentHash, VisualHash)>) {
        self.known.extend(found);
    }
}

/// Works out the hashes of photos that have none yet.
///
/// # Errors
///
/// Fails only when the work is cancelled.
pub fn analyse(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    cache: Option<&Path>,
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, VisualHash)>, Cancelled> {
    let done = AtomicUsize::new(0);
    let found: Vec<Option<(ContentHash, VisualHash)>> = photos
        .par_iter()
        .map(|(relative, content)| {
            if cancel.is_requested() {
                return Err(Cancelled);
            }
            let looks =
                thumbnail(root, relative, *content, cache).map(|t| (*content, looks_of(&t)));
            report(done.fetch_add(1, Ordering::Relaxed) + 1, photos.len());
            Ok(looks)
        })
        .collect::<Result<_, _>>()?;
    Ok(found.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, Rgb, RgbImage};

    use super::*;
    use crate::picture::encode_jpeg;

    #[test]
    fn hashes_are_worked_out_and_remembered() {
        let (root, cache) =
            (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
        let ramp = RgbImage::from_fn(90, 60, |x, _| Rgb([u8::try_from(x * 2).unwrap_or(255); 3]));
        fs::write(root.path().join("a.jpg"), encode_jpeg(&DynamicImage::ImageRgb8(ramp), 90))
            .expect("write");
        let content = ContentHash::from_bytes([3; 32]);
        let photos = [
            (PathBuf::from("a.jpg"), content),
            (PathBuf::from("gone.jpg"), ContentHash::from_bytes([4; 32])),
        ];
        let found =
            analyse(root.path(), &photos, Some(cache.path()), &Cancel::default(), &|_, _| {})
                .expect("done");
        assert_eq!(found.len(), 1);
        let mut looks = Looks::default();
        looks.extend(found);
        looks.save(cache.path()).expect("save");
        let back = Looks::load(cache.path());
        assert_eq!(back, looks);
        assert!(back.get(content).is_some() && back.len() == 1 && !back.is_empty());
    }

    #[test]
    fn a_cancelled_analysis_stops_and_junk_lines_are_skipped() {
        let root = tempfile::tempdir().expect("temp");
        let cancel = Cancel::default();
        cancel.request();
        let photos = [(PathBuf::from("a.jpg"), ContentHash::from_bytes([1; 32]))];
        assert!(analyse(root.path(), &photos, None, &cancel, &|_, _| {}).is_err());
        fs::write(file(root.path()), "junk\nzz\tyy\n").expect("write");
        assert!(Looks::load(root.path()).is_empty());
    }
}
