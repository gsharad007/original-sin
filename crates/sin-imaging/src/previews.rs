//! Screen-size copies of photos on disks that come and go, kept in the
//! cache so they can be looked at and edited while their disk is away.

use std::fs;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat};
use sin_core::ContentHash;

use crate::files::replace_cached;
use crate::picture::{base, encode_jpeg, thumbnail_file};
use crate::thumbs::{Usage, usage_of};

/// The folder of the cache the copies are in.
const FOLDER: &str = "previews";

/// The longest side of a copy.
const SIDE: u32 = 2560;
const QUALITY: u8 = 85;

/// Where the copy of the photo with this content is kept in `cache`.
#[must_use]
pub fn file(cache: &Path, content: ContentHash) -> PathBuf {
    let hex = content.to_string();
    let shelf = hex.get(..2).unwrap_or_default();
    cache.join(FOLDER).join(shelf).join(format!("{hex}.jpg"))
}

/// Whether the file is a JPEG written to its end: one cut short by a crash
/// is made again.
fn is_whole(file: &Path) -> bool {
    let ends = || {
        let (mut file, mut ends) = (fs::File::open(file)?, [0; 4]);
        let (start, end) = ends.split_at_mut(2);
        file.read_exact(start)?;
        file.seek(io::SeekFrom::End(-2))?;
        file.read_exact(end).map(|()| ends)
    };
    ends().is_ok_and(|ends: [u8; 4]| ends == [0xFF, 0xD8, 0xFF, 0xD9])
}

/// Makes the photo's copy, unless it is kept already. False when the photo
/// cannot be read or the cache written.
#[must_use]
pub fn keep((root, relative): (&Path, &Path), content: ContentHash, cache: &Path) -> bool {
    let file = file(cache, content);
    let made = || base(root, relative, SIDE).map(|picture| encode_jpeg(&picture, QUALITY));
    is_whole(&file) || made().is_some_and(|jpeg| replace_cached(&file, &jpeg).is_ok())
}

/// The largest picture kept of a photo: its copy, or its thumbnail.
#[must_use]
pub fn kept(cache: &Path, content: ContentHash) -> Option<DynamicImage> {
    let files = [file(cache, content), thumbnail_file(cache, content)];
    files.iter().find_map(|file| {
        let bytes = fs::read(file).ok()?;
        image::load_from_memory_with_format(&bytes, ImageFormat::Jpeg).ok()
    })
}

/// How much the copies take.
#[must_use]
pub fn usage(cache: &Path) -> Usage {
    usage_of(&cache.join(FOLDER))
}

/// Removes every copy.
///
/// # Errors
///
/// Fails when they cannot be removed.
pub fn clear(cache: &Path) -> io::Result<()> {
    let folder = cache.join(FOLDER);
    if folder.exists() { fs::remove_dir_all(folder) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use image::RgbImage;

    use super::*;

    #[test]
    fn a_copy_is_kept_once_and_shown_before_the_thumbnail() {
        let (root, cache) =
            (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
        let photo = DynamicImage::ImageRgb8(RgbImage::new(3000, 1500));
        fs::write(root.path().join("a.jpg"), encode_jpeg(&photo, 60)).expect("photo");
        let content = ContentHash::from_bytes([5; 32]);
        let a = Path::new("a.jpg");
        assert!(kept(cache.path(), content).is_none());
        assert!(crate::picture::keep_thumbnail((root.path(), a), content, cache.path()));
        assert_eq!(kept(cache.path(), content).expect("thumbnail").width(), 256);
        for damaged in [&b""[..], b"\xFF\xD8 cut short", &[0; 64]] {
            let file = file(cache.path(), content);
            fs::create_dir_all(file.parent().expect("shelf")).expect("mkdir");
            fs::write(file, damaged).expect("damaged");
            assert!(keep((root.path(), a), content, cache.path()));
            assert_eq!(kept(cache.path(), content).expect("made again").width(), SIDE);
        }
        let copy = kept(cache.path(), content).expect("copy");
        assert_eq!((copy.width(), copy.height()), (SIDE, SIDE / 2));
        fs::remove_file(root.path().join("a.jpg")).expect("disk away");
        assert!(keep((root.path(), a), content, cache.path()), "kept already");
        assert!(!keep((root.path(), a), ContentHash::from_bytes([6; 32]), cache.path()));
        assert_eq!(usage(cache.path()).files, 1);
        clear(cache.path()).expect("cleared");
        clear(cache.path()).expect("nothing to clear");
        assert_eq!(usage(cache.path()), Usage::default());
        assert_eq!(kept(cache.path(), content).expect("thumbnail").width(), 256);
    }
}
