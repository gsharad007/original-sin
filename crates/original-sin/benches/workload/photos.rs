//! Photos read, shown small and large, and hashed.

use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageFormat, RgbImage};
use sin_core::ContentHash;
use sin_imaging::picture::{base, decode, decode_at, keep_thumbnail, looks_of, thumbnail};
use sin_output::export::{Effort, Format, encode};

use super::samples::{WHOLE, camera_jpeg, encoded, scene};
use super::{Bench, Done, raw};

/// The sides the viewer keeps a photo at and fits it to the screen.
const VIEWED: u32 = 3840;
const IN_A_WINDOW: u32 = 2000;

pub(super) fn run(bench: &Bench) -> Done {
    let folder = tempfile::tempdir()?;
    let root = folder.path();
    if bench.wants_any(&["read jpeg", "thumb jpeg", "show jpeg", "hash", "looks"]) {
        fs::write(root.join("a.jpg"), camera_jpeg(WHOLE, 7))?;
        jpeg(bench, root)?;
    }
    others(bench, root)?;
    given(bench)
}

fn jpeg(bench: &Bench, root: &Path) -> Done {
    let photo = Path::new("a.jpg");
    let bytes = fs::read(root.join(photo))?;
    let content = ContentHash::from_bytes([7; 32]);
    let small = thumbnail(root, photo, content, None).ok_or("no thumbnail")?;
    bench.time("read jpeg", || decode(&bytes, photo))?;
    bench.time("show jpeg", || base(root, photo, VIEWED))?;
    bench.time("show jpeg, in a window", || base(root, photo, IN_A_WINDOW))?;
    bench.time("thumb jpeg", || thumbnail(root, photo, content, None))?;
    let cache = root.join("cache");
    keep_thumbnail((root, photo), content, &cache).then_some(()).ok_or("not kept")?;
    bench.time("thumb jpeg, kept before", || thumbnail(root, photo, content, Some(&cache)))?;
    bench.time("looks of a thumbnail", || looks_of(&small))?;
    bench.time("hash of a picture", || sin_engine::picture_hash(&bytes))
}

/// The other kinds of photo, each read whole and as a thumbnail.
fn others(bench: &Bench, root: &Path) -> Done {
    if !bench.wants_any(&["png", "webp", "tiff", "avif", "dng"]) {
        return Ok(());
    }
    let picture = scene((2400, 1800), 3);
    for (kind, format) in
        [("png", ImageFormat::Png), ("webp", ImageFormat::WebP), ("tiff", ImageFormat::Tiff)]
    {
        read(bench, root, (kind, kind), &encoded(&picture, format)?)?;
    }
    let avif = encode(&picture.into(), Format::Avif { quality: 80 }, Effort::Quick)?;
    read(bench, root, ("avif", "avif"), &avif)?;
    raws(bench, root)
}

/// Raw files with the sensor behind the scene kept in the usual ways.
fn raws(bench: &Bench, root: &Path) -> Done {
    if !bench.wants_any(&["dng"]) {
        return Ok(());
    }
    for (kind, bytes) in raw::files(WHOLE) {
        read(bench, root, (kind, "dng"), &bytes)?;
        let photo = Path::new("half.dng");
        bench.time(&format!("show {kind}, half"), || decode_at(&bytes, photo, WHOLE.0 / 3))?;
    }
    Ok(())
}

fn read(bench: &Bench, root: &Path, (kind, ending): (&str, &str), bytes: &[u8]) -> Done {
    let photo = PathBuf::from(format!("photo.{ending}"));
    fs::write(root.join(&photo), bytes)?;
    decode(bytes, &photo).ok_or_else(|| format!("{kind} is not read"))?;
    bench.time(&format!("read {kind}"), || decode(bytes, &photo))?;
    let content = ContentHash::from_bytes([1; 32]);
    bench.time(&format!("thumb {kind}"), || thumbnail(root, &photo, content, None))
}

/// The photos of the folder `SIN_WORKLOAD_PHOTOS` names, read whole and as
/// thumbnails.
fn given(bench: &Bench) -> Done {
    let Some(root) = std::env::var_os("SIN_WORKLOAD_PHOTOS").map(PathBuf::from) else {
        return Ok(());
    };
    let mut names: Vec<PathBuf> =
        fs::read_dir(&root)?.filter_map(|file| Some(file.ok()?.file_name().into())).collect();
    names.sort_unstable();
    for photo in names {
        let bytes = fs::read(root.join(&photo))?;
        let content = ContentHash::from_bytes([2; 32]);
        bench.time(&format!("read {}", photo.display()), || decode(&bytes, &photo))?;
        bench.time(&format!("thumb {}", photo.display()), || {
            thumbnail(&root, &photo, content, None)
        })?;
    }
    Ok(())
}

/// The scene at the size the models look at photos.
pub(super) fn looked_at() -> RgbImage {
    scene((1024, 768), 11)
}
