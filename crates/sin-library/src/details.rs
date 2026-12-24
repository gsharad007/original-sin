//! Camera settings for the info panel, and what a file this app made was
//! made from, read on demand from one file.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use exif::{In, Tag};
use sin_catalog::xmp;
use sin_core::MediaKind;

use crate::sidecar::sidecar_of;

const SHOWN: [(&str, Tag); 10] = [
    ("Camera maker", Tag::Make),
    ("Camera", Tag::Model),
    ("Lens", Tag::LensModel),
    ("Exposure", Tag::ExposureTime),
    ("Aperture", Tag::FNumber),
    ("ISO", Tag::PhotographicSensitivity),
    ("Focal length", Tag::FocalLength),
    ("Flash", Tag::Flash),
    ("Taken", Tag::DateTimeOriginal),
    ("Software", Tag::Software),
];

/// How much of a video's end is looked through for how it was made.
const TAIL: i64 = 4 << 20;

/// Label and value pairs; empty when the file has no readable EXIF and
/// does not say what it was made from. Of a video only its end is read.
#[must_use]
pub fn details(root: &Path, relative: &Path) -> Vec<(String, String)> {
    let path = root.join(relative);
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let (bytes, mut found) = if MediaKind::from_extension(extension) == Some(MediaKind::Video) {
        (end_of(&path).unwrap_or_default(), Vec::new())
    } else {
        let bytes = fs::read(&path).unwrap_or_default();
        let found = photo_details(&bytes);
        (bytes, found)
    };
    let beside = || xmp::making(&fs::read_to_string(sidecar_of(root, relative)).ok()?);
    let making = xmp::making_in(&bytes).or_else(beside);
    found.extend(making.map(|making| ("Made from".to_owned(), making.summary())));
    found
}

/// The last of a file, or all of a short one.
fn end_of(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    if file.metadata()?.len() > TAIL.unsigned_abs() {
        file.seek(SeekFrom::End(-TAIL))?;
    }
    let mut end = Vec::new();
    file.read_to_end(&mut end)?;
    Ok(end)
}

/// The photo's size and what its camera says.
fn photo_details(bytes: &[u8]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    if let Ok(size) = imagesize::blob_size(bytes) {
        found.push(("Pixels".to_owned(), format!("{} \u{d7} {}", size.width, size.height)));
    }
    found.extend(exif_details(bytes));
    found
}

fn exif_details(bytes: &[u8]) -> Vec<(String, String)> {
    let Some(exif) = sin_engine::exif_in(bytes) else { return Vec::new() };
    SHOWN
        .iter()
        .filter_map(|(label, tag)| {
            let field = exif.get_field(*tag, In::PRIMARY)?;
            let shown = field.display_value().with_unit(&exif).to_string();
            let shown = shown.trim_matches('"').trim().to_owned();
            (!shown.is_empty()).then(|| ((*label).to_owned(), shown))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Making, Original};
    use sin_engine::fixture;

    use super::*;
    use crate::tell_making;

    fn with_model(jpeg: &[u8]) -> Vec<u8> {
        fixture::with_exif(jpeg, &[fixture::text(Tag::Model, "TestCam")])
    }

    #[test]
    fn details_list_pixels_and_camera() {
        let root = tempfile::tempdir().expect("temp");
        let image = image::DynamicImage::new_rgb8(12, 8);
        let jpeg = sin_imaging::picture::encode_jpeg(&image, 80);
        fs::write(root.path().join("a.jpg"), with_model(&jpeg)).expect("write");
        let found = details(root.path(), Path::new("a.jpg"));
        assert!(found.contains(&("Pixels".to_owned(), "12 \u{d7} 8".to_owned())));
        assert!(found.contains(&("Camera".to_owned(), "TestCam".to_owned())));
    }

    fn made_from(root: &Path, name: &str) -> Option<String> {
        let found = details(root, Path::new(name)).into_iter();
        found.filter(|(label, _)| label == "Made from").map(|(_, value)| value).next()
    }

    #[test]
    fn what_a_file_was_made_from_is_read_from_it_or_beside_it() {
        let root = tempfile::tempdir().expect("temp");
        let from = |names: &[&str]| {
            let content = sin_engine::hash_of(b"an original");
            let originals = names.iter().map(|name| Original::whole(Path::new(name), content));
            Making::new("collage", originals.collect())
        };
        let packet = xmp::telling(None, &from(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"]));
        let long = vec![0; usize::try_from(TAIL).expect("small") + 9];
        fs::write(root.path().join("Slideshow.mp4"), [&long, packet.as_bytes()].concat())
            .expect("video");
        fs::write(root.path().join("clip.avi"), b"RIFF").expect("video");
        tell_making(root.path(), Path::new("clip.avi"), &from(&["clip.avi"])).expect("sidecar");
        let video = made_from(root.path(), "Slideshow.mp4");
        assert_eq!(video.as_deref(), Some("a.jpg, b.jpg, c.jpg and 1 more"));
        assert_eq!(made_from(root.path(), "clip.avi").as_deref(), Some("clip.avi"));
    }

    #[test]
    fn missing_or_plain_files_have_few_details() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(details(root.path(), Path::new("gone.jpg")), Vec::<(String, String)>::new());
        fs::write(root.path().join("x.txt"), b"hello").expect("write");
        assert_eq!(details(root.path(), Path::new("x.txt")), Vec::<(String, String)>::new());
    }
}
