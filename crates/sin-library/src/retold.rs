//! Reading again what sidecars say that another program wrote.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use sin_catalog::{Albums, Meta, Shares};
use sin_core::MediaKind;

use crate::sidecar::{
    albums_file, copy_named, fresh_albums, fresh_shares, is_whole, read_meta_of, read_meta_or,
    said_by, shares_file,
};

/// What is said now of a library that was written by another program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Retold {
    /// What a photo's sidecar says, or that of one of its virtual copies, by
    /// the photo's path and the copy's number.
    pub photos: Vec<(PathBuf, u16, Meta)>,
    /// The albums, if they were written.
    pub albums: Option<Albums>,
    /// How albums are shared, if that was written.
    pub shares: Option<Shares>,
}

/// What these files say now, given by their full paths.
///
/// They are sidecars in the library at `root` or a folder added to it, and
/// the library's own records. A damaged one says nothing, and a sidecar of no photo is about none.
#[must_use]
pub fn retold(root: &Path, files: &[PathBuf]) -> Retold {
    let is_written = |file: PathBuf| files.contains(&file);
    let whole = files.iter().filter(|file| is_sidecar(file) && !is_damaged(file));
    Retold {
        photos: whole.flat_map(|sidecar| retold_by(root, sidecar)).collect(),
        albums: is_written(albums_file(root)).then(|| fresh_albums(root)).flatten(),
        shares: is_written(shares_file(root)).then(|| fresh_shares(root)).flatten(),
    }
}

/// Whether the file is one that says something of a photo beside it.
pub(crate) fn is_sidecar(file: &Path) -> bool {
    file.extension().is_some_and(|end| end.eq_ignore_ascii_case("xmp"))
}

fn is_damaged(sidecar: &Path) -> bool {
    sidecar.exists() && !fs::read_to_string(sidecar).is_ok_and(|text| is_whole(&text))
}

fn retold_by(root: &Path, sidecar: &Path) -> Vec<(PathBuf, u16, Meta)> {
    let folder = sidecar.parent().unwrap_or(root);
    let place = |name: &OsStr| {
        let photo = folder.join(name);
        photo.strip_prefix(root).map(Path::to_path_buf).unwrap_or(photo)
    };
    if let Some((photo, copy)) = sidecar.file_name().and_then(copy_named) {
        let photo = place(OsStr::new(photo));
        let is_there = sidecar.is_file() && root.join(&photo).is_file();
        let meta = is_there.then(|| read_meta_of(root, &photo, copy));
        return meta.map(|meta| (photo, copy, meta)).into_iter().collect();
    }
    let photos = photos_of(folder, sidecar).into_iter().map(|name| place(&name));
    photos.map(|photo| (photo.clone(), 0, meta(root, &photo))).collect()
}

/// What is said of a photo, by itself if it has no sidecar any more.
fn meta(root: &Path, photo: &Path) -> Meta {
    let has_sidecar = crate::sidecar_of(root, photo).is_file();
    let said = if has_sidecar { None } else { said_by(&root.join(photo)) };
    read_meta_or(root, photo, said.as_ref())
}

/// The photos in the folder a sidecar is named after, by their whole names
/// or without their endings.
fn photos_of(folder: &Path, sidecar: &Path) -> Vec<OsString> {
    let Some(named) = sidecar.file_stem() else { return Vec::new() };
    let is_its = |name: &OsString| {
        let photo = Path::new(name);
        is_media(photo) && (name == named || photo.file_stem() == Some(named))
    };
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files.map(|file| file.file_name()).filter(is_its).collect()
}

fn is_media(file: &Path) -> bool {
    let ending = file.extension().and_then(OsStr::to_str).unwrap_or_default();
    MediaKind::from_extension(ending).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write_meta_of;

    fn library(files: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temp");
        for file in files {
            fs::write(root.path().join(file), b"photo").expect("write");
        }
        root
    }

    fn rated(stars: u8) -> Meta {
        Meta { rating: sin_catalog::Rating::new(stars).unwrap_or_default(), ..Meta::default() }
    }

    fn told(root: &tempfile::TempDir, sidecar: &str) -> Vec<(PathBuf, u16, bool)> {
        let told = retold(root.path(), &[root.path().join(sidecar)]);
        told.photos.into_iter().map(|(photo, copy, meta)| (photo, copy, meta == rated(4))).collect()
    }

    #[test]
    fn a_sidecar_tells_of_the_photo_or_the_copy_it_is_named_after() {
        let root = library(&["a.jpg", "b.jpg"]);
        for copy in [0, 2] {
            write_meta_of(root.path(), Path::new("a.jpg"), copy, &rated(4)).expect("written");
        }
        assert_eq!(told(&root, "a.jpg.xmp"), [("a.jpg".into(), 0, true)]);
        assert_eq!(told(&root, "a.jpg.copy2.xmp"), [("a.jpg".into(), 2, true)]);
        assert_eq!(told(&root, "a.jpg.copy3.xmp"), [], "there is none");
        assert_eq!(told(&root, "gone.jpg.xmp"), []);
        assert_eq!(told(&root, "a.jpg.txt"), [], "no sidecar");
        fs::remove_file(root.path().join("a.jpg.xmp")).expect("removed");
        assert_eq!(told(&root, "a.jpg.xmp"), [("a.jpg".into(), 0, false)], "nothing is said now");
    }

    #[test]
    fn a_sidecar_without_an_ending_tells_of_the_raw_and_its_jpeg() {
        let root = library(&["a.CR2", "a.JPG", "a.txt", "ab.jpg"]);
        fs::write(root.path().join("a.xmp"), sin_catalog::xmp::write(None, &rated(4))).expect("x");
        let mut told = told(&root, "a.xmp");
        told.sort();
        assert_eq!(told, [("a.CR2".into(), 0, true), ("a.JPG".into(), 0, true)]);
    }

    #[test]
    fn a_damaged_sidecar_says_nothing_and_photos_elsewhere_go_by_their_full_path() {
        let (root, other) = (library(&["a.jpg"]), library(&["b.jpg"]));
        fs::write(root.path().join("a.jpg.xmp"), "<x:xmpmeta half").expect("write");
        assert_eq!(told(&root, "a.jpg.xmp"), []);
        let sidecar = other.path().join("b.jpg.xmp");
        fs::write(&sidecar, sin_catalog::xmp::write(None, &rated(4))).expect("write");
        let told = retold(root.path(), &[sidecar]);
        assert_eq!(told.photos, [(other.path().join("b.jpg"), 0, rated(4))]);
        assert_eq!((told.albums, told.shares), (None, None));
    }

    #[test]
    fn albums_and_shares_are_read_unless_damaged() {
        let root = library(&["a.jpg"]);
        let mut albums = Albums::default();
        albums.add("Trip", [Path::new("a.jpg")]);
        crate::save_albums(root.path(), &albums).expect("saved");
        let files = [albums_file(root.path()), shares_file(root.path())];
        let told = retold(root.path(), &files);
        assert_eq!((told.albums, told.shares), (Some(albums), None), "nothing is shared");
        let mut shares = Shares::default();
        shares.set(
            "Trip",
            sin_catalog::shares::Share::new(["ann@example.com".to_owned()].into(), true),
        );
        crate::save_shares(root.path(), &shares).expect("saved");
        fs::write(&files[0], "{half").expect("write");
        let told = retold(root.path(), &files);
        assert_eq!((told.albums, told.shares), (None, Some(shares)));
    }
}
