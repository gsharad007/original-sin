//! Metadata lives in XMP sidecars next to each photo, never inside it.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sin_catalog::{Albums, Meta, xmp};

use crate::files::replace;

const FOLDER: &str = ".original-sin";
const ALBUMS: &str = "albums.json";

fn appended(photo: &Path, extension: &str) -> PathBuf {
    let mut name = photo.file_name().map(OsString::from).unwrap_or_default();
    name.push(".");
    name.push(extension);
    photo.with_file_name(name)
}

/// The sidecar of a photo: an existing `IMG_1.JPG.xmp` or `IMG_1.xmp`, or
/// where a new `IMG_1.JPG.xmp` would go.
pub fn sidecar_of(root: &Path, relative: &Path) -> PathBuf {
    let photo = root.join(relative);
    let candidates = ["xmp", "XMP"]
        .into_iter()
        .flat_map(|ext| [appended(&photo, ext), photo.with_extension(ext)]);
    candidates.into_iter().find(|c| c.is_file()).unwrap_or_else(|| appended(&photo, "xmp"))
}

pub fn read_meta(root: &Path, relative: &Path) -> Meta {
    fs::read_to_string(sidecar_of(root, relative)).map(|text| xmp::read(&text)).unwrap_or_default()
}

/// Writes the metadata into the photo's sidecar, keeping whatever other tools
/// stored there. A photo with nothing to say and no sidecar gets none.
pub fn write_meta(root: &Path, relative: &Path, meta: &Meta) -> io::Result<()> {
    if !root.join(relative).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the photo is gone"));
    }
    let target = sidecar_of(root, relative);
    let existing = fs::read_to_string(&target).ok();
    if existing.is_none() && meta.is_empty() {
        return Ok(());
    }
    replace(&target, xmp::write(existing.as_deref(), meta).as_bytes())
}

pub fn albums_file(root: &Path) -> PathBuf {
    root.join(FOLDER).join(ALBUMS)
}

pub fn load_albums(root: &Path) -> Albums {
    fs::read_to_string(albums_file(root)).map(|text| Albums::from_json(&text)).unwrap_or_default()
}

pub fn save_albums(root: &Path, albums: &Albums) -> io::Result<()> {
    replace(&albums_file(root), albums.to_json().as_bytes())
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Rating, Tag};

    use super::*;

    fn rated() -> Meta {
        Meta {
            rating: Rating::new(3).expect("rating"),
            tags: Tag::parse("Trips/Rome").into_iter().collect(),
            ..Meta::default()
        }
    }

    #[test]
    fn metadata_round_trips_through_a_new_sidecar() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("a.jpg"), b"photo").expect("write");
        write_meta(root.path(), Path::new("a.jpg"), &rated()).expect("write meta");
        assert!(root.path().join("a.jpg.xmp").is_file());
        assert_eq!(read_meta(root.path(), Path::new("a.jpg")), rated());
        assert_eq!(fs::read(root.path().join("a.jpg")).expect("read"), b"photo");
    }

    #[test]
    fn an_existing_lightroom_style_sidecar_is_used() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("b.cr2"), b"raw").expect("write");
        fs::write(root.path().join("b.xmp"), xmp::write(None, &rated())).expect("write");
        assert_eq!(sidecar_of(root.path(), Path::new("b.cr2")), root.path().join("b.xmp"));
        assert_eq!(read_meta(root.path(), Path::new("b.cr2")), rated());
        write_meta(root.path(), Path::new("b.cr2"), &Meta::default()).expect("clear");
        assert!(read_meta(root.path(), Path::new("b.cr2")).is_empty());
        assert!(!root.path().join("b.cr2.xmp").exists());
    }

    #[test]
    fn nothing_is_written_for_empty_metadata_or_missing_photos() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("c.jpg"), b"photo").expect("write");
        write_meta(root.path(), Path::new("c.jpg"), &Meta::default()).expect("nothing");
        assert!(!root.path().join("c.jpg.xmp").exists());
        assert!(write_meta(root.path(), Path::new("gone.jpg"), &rated()).is_err());
        assert!(read_meta(root.path(), Path::new("gone.jpg")).is_empty());
    }

    #[test]
    fn albums_are_kept_in_the_library() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(load_albums(root.path()), Albums::default());
        let mut albums = Albums::default();
        albums.add("Trip", [Path::new("a.jpg")]);
        save_albums(root.path(), &albums).expect("save");
        assert_eq!(load_albums(root.path()), albums);
        assert!(albums_file(root.path()).starts_with(root.path().join(".original-sin")));
    }
}
