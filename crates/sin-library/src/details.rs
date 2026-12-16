//! Camera settings for the info panel, read on demand from one file.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use exif::{In, Tag};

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

/// Label and value pairs; empty when the file has no readable EXIF.
#[must_use]
pub fn details(root: &Path, relative: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = fs::read(root.join(relative)) else { return Vec::new() };
    let mut found = Vec::new();
    if let Ok(size) = imagesize::blob_size(&bytes) {
        found.push(("Pixels".to_owned(), format!("{} \u{d7} {}", size.width, size.height)));
    }
    found.extend(exif_details(&bytes));
    found
}

fn exif_details(bytes: &[u8]) -> Vec<(String, String)> {
    let Ok(exif) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) else {
        return Vec::new();
    };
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
    use exif::{Field, Value};

    use super::*;

    fn with_model(jpeg: &[u8]) -> Vec<u8> {
        let field = Field {
            tag: Tag::Model,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"TestCam".to_vec()]),
        };
        let mut writer = exif::experimental::Writer::new();
        writer.push_field(&field);
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).expect("exif");
        let payload = [b"Exif\0\0".as_slice(), &tiff.into_inner()].concat();
        let length = u16::try_from(payload.len() + 2).expect("small");
        [&jpeg[..2], &[0xFF, 0xE1], &length.to_be_bytes(), &payload, &jpeg[2..]].concat()
    }

    #[test]
    fn details_list_pixels_and_camera() {
        let root = tempfile::tempdir().expect("temp");
        let image = image::DynamicImage::new_rgb8(12, 8);
        let jpeg = crate::picture::encode_jpeg(&image, 80);
        fs::write(root.path().join("a.jpg"), with_model(&jpeg)).expect("write");
        let found = details(root.path(), Path::new("a.jpg"));
        assert!(found.contains(&("Pixels".to_owned(), "12 \u{d7} 8".to_owned())));
        assert!(found.contains(&("Camera".to_owned(), "TestCam".to_owned())));
    }

    #[test]
    fn missing_or_plain_files_have_few_details() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(details(root.path(), Path::new("gone.jpg")), Vec::<(String, String)>::new());
        fs::write(root.path().join("x.txt"), b"hello").expect("write");
        assert_eq!(details(root.path(), Path::new("x.txt")), Vec::<(String, String)>::new());
    }
}
