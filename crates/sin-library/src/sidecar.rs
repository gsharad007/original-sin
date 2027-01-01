//! Metadata lives in XMP sidecars next to each photo, never inside it. A
//! photo with no sidecar starts with what it says of itself; once it has
//! one, the sidecar is the record.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sin_catalog::{Albums, Making, Meta, Shares, xmp};
use sin_core::{MediaKind, Said};
use sin_engine::Unreadable;

use sin_imaging::files::replace;

pub(crate) const FOLDER: &str = ".original-sin";
pub(crate) const ALBUMS: &str = "albums.json";
pub(crate) const SHARES: &str = "shared.json";

/// What a file about to be written over holds, or nothing if it is not
/// there. Any other failure is an error: taken as nothing, all the file
/// holds would be lost.
fn existing(file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// The sidecar about to be written into, or nothing if it is not there. One
/// that is damaged is an error, as what it holds would be lost.
fn existing_packet(sidecar: &Path) -> io::Result<Option<String>> {
    let text = existing(sidecar)?;
    if text.as_deref().is_none_or(is_whole) { Ok(text) } else { Err(damaged(sidecar)) }
}

/// Whether all a sidecar holds can be read, and so kept. A blank one holds
/// nothing.
pub(crate) fn is_whole(sidecar: &str) -> bool {
    sidecar.trim().is_empty() || xmp::is_packet(sidecar)
}

fn damaged(file: &Path) -> io::Error {
    let said = format!("{} is damaged, so it is left as it is", file.display());
    io::Error::new(io::ErrorKind::InvalidData, said)
}

fn appended(photo: &Path, extension: &str) -> PathBuf {
    let mut name = photo.file_name().map(OsString::from).unwrap_or_default();
    name.push(".");
    name.push(extension);
    photo.with_file_name(name)
}

/// The sidecar of a photo: an existing `IMG_1.JPG.xmp` or `IMG_1.xmp`, or
/// where a new `IMG_1.JPG.xmp` would go.
#[must_use]
pub fn sidecar_of(root: &Path, relative: &Path) -> PathBuf {
    let photo = root.join(relative);
    let candidates = ["xmp", "XMP"]
        .into_iter()
        .flat_map(|ext| [appended(&photo, ext), photo.with_extension(ext)]);
    candidates.into_iter().find(|c| c.is_file()).unwrap_or_else(|| appended(&photo, "xmp"))
}

/// What the photo's sidecar holds, or nothing if it has none.
#[must_use]
pub fn read_meta(root: &Path, relative: &Path) -> Meta {
    read_meta_or(root, relative, None)
}

/// What the photo's sidecar holds or, if it has none, what the photo says.
#[must_use]
pub fn read_meta_or(root: &Path, relative: &Path, said: Option<&Said>) -> Meta {
    read_meta_or_else(root, relative, || said.map(Meta::told).unwrap_or_default())
}

/// As [`read_meta_or`], reading the photo itself only if it has no sidecar.
pub(crate) fn read_meta_or_own(root: &Path, relative: &Path) -> Meta {
    let own = || said_by(&root.join(relative)).as_ref().map(Meta::told).unwrap_or_default();
    read_meta_or_else(root, relative, own)
}

fn read_meta_or_else(root: &Path, relative: &Path, own: impl FnOnce() -> Meta) -> Meta {
    fs::read_to_string(sidecar_of(root, relative)).map_or_else(|_| own(), |text| xmp::read(&text))
}

/// The largest photo read to see whether it says anything.
const LARGEST: u64 = 256 << 20;

/// What the photo itself says, if anything.
pub(crate) fn said_by(photo: &Path) -> Option<Said> {
    let extension = photo.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let small = fs::metadata(photo).is_ok_and(|m| m.len() <= LARGEST);
    let read = small && MediaKind::from_extension(extension) == Some(MediaKind::Photo);
    let bytes = read.then(|| fs::read(photo).ok()).flatten()?;
    sin_engine::said_in(&bytes)
}

/// Writes the metadata into the photo's sidecar, keeping whatever other tools
/// stored there.
///
/// A photo with nothing to say and no sidecar gets none, unless the photo
/// itself says something that was taken off.
///
/// # Errors
///
/// Fails when the sidecar cannot be read or written.
pub fn write_meta(root: &Path, relative: &Path, meta: &Meta) -> io::Result<()> {
    let photo = root.join(relative);
    if !photo.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the photo is gone"));
    }
    let target = sidecar_of(root, relative);
    // WHY: taking off the last of what the photo itself says needs a sidecar to say so
    if meta.is_empty() && existing(&target)?.is_none() && said_by(&photo).is_none() {
        return Ok(());
    }
    write_packet(&target, meta)
}

fn write_packet(sidecar: &Path, meta: &Meta) -> io::Result<()> {
    let existing = existing_packet(sidecar)?;
    replace(sidecar, xmp::write(existing.as_deref(), meta).as_bytes())
}

/// Has the sidecar of a file just made say how it was made, keeping all
/// else it says: for kinds of file with no place for that inside.
///
/// # Errors
///
/// Fails when the sidecar cannot be read or written.
pub fn tell_making(root: &Path, relative: &Path, making: &Making) -> io::Result<()> {
    let target = sidecar_of(root, relative);
    let existing = existing_packet(&target)?;
    replace(&target, xmp::telling(existing.as_deref(), making).as_bytes())
}

/// The sidecar of a photo's virtual copy, which holds all the copy is:
/// `IMG_1.JPG.copy2.xmp` for copy 2 of `IMG_1.JPG`.
#[must_use]
pub fn copy_sidecar(root: &Path, relative: &Path, copy: u16) -> PathBuf {
    appended(&root.join(relative), &format!("copy{copy}.xmp"))
}

/// The photo's name and copy number a sidecar's name gives, if it names a
/// virtual copy's.
pub(crate) fn copy_named(name: &OsStr) -> Option<(&str, u16)> {
    let (photo, number) = name.to_str()?.strip_suffix(".xmp")?.rsplit_once(".copy")?;
    let digits = !number.starts_with('0') && number.bytes().all(|b| b.is_ascii_digit());
    let copy = number.parse().ok().filter(|&copy| digits && copy > 0 && !photo.is_empty())?;
    Some((photo, copy))
}

/// The virtual copies kept in one folder: each photo's path, as `folder`
/// is given, with a copy's number. A copy whose photo is gone is left out.
pub(crate) fn copies_in(root: &Path, folder: &Path) -> Vec<(PathBuf, u16)> {
    let Ok(listing) = fs::read_dir(root.join(folder)) else { return Vec::new() };
    let named = listing.filter_map(Result::ok).filter_map(|found| {
        let name = found.file_name();
        let (photo, copy) = copy_named(&name)?;
        Some((folder.join(photo), copy))
    });
    named.filter(|(photo, _)| root.join(photo).is_file()).collect()
}

/// What the photo's sidecar holds, or for a virtual copy its own.
#[must_use]
pub fn read_meta_of(root: &Path, relative: &Path, copy: u16) -> Meta {
    if copy == 0 {
        return read_meta(root, relative);
    }
    let text = fs::read_to_string(copy_sidecar(root, relative, copy));
    text.map(|text| xmp::read(&text)).unwrap_or_default()
}

/// Writes the metadata of a photo, or of one of its virtual copies. A
/// copy's sidecar is written even when it says nothing, as it is what
/// keeps the copy.
///
/// # Errors
///
/// Fails when a sidecar cannot be read or written.
pub fn write_meta_of(root: &Path, relative: &Path, copy: u16, meta: &Meta) -> io::Result<()> {
    if copy == 0 {
        return write_meta(root, relative, meta);
    }
    if !root.join(relative).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the photo is gone"));
    }
    write_packet(&copy_sidecar(root, relative, copy), meta)
}

/// What one of the library's own records holds, as `read` understands it;
/// nothing if the file is missing or blank.
fn record<T: Default>(file: &Path, read: fn(&str) -> Option<T>) -> io::Result<T> {
    let text = existing(file)?.filter(|text| !text.trim().is_empty());
    let Some(text) = text else { return Ok(T::default()) };
    read(&text).ok_or_else(|| damaged(file))
}

/// The library's own records that are there but cannot be read, and why.
pub(crate) fn unread_records(root: &Path) -> Vec<Unreadable> {
    let (albums, shares) = (albums_file(root), shares_file(root));
    let failed = [
        record(&albums, Albums::read).err().map(|why| Unreadable::new(albums, &why)),
        record(&shares, Shares::read).err().map(|why| Unreadable::new(shares, &why)),
    ];
    failed.into_iter().flatten().chain(crate::folders::unread(root)).collect()
}

/// Where the library's albums are kept.
#[must_use]
pub fn albums_file(root: &Path) -> PathBuf {
    root.join(FOLDER).join(ALBUMS)
}

/// The library's albums; none if the file is missing or cannot be read.
#[must_use]
pub fn load_albums(root: &Path) -> Albums {
    record(&albums_file(root), Albums::read).unwrap_or_default()
}

/// The library's albums, if the file is there and can be read.
pub(crate) fn fresh_albums(root: &Path) -> Option<Albums> {
    let file = albums_file(root);
    record(&file, Albums::read).ok().filter(|_| file.is_file())
}

/// How albums are shared, if the file is there and can be read.
pub(crate) fn fresh_shares(root: &Path) -> Option<Shares> {
    let file = shares_file(root);
    record(&file, Shares::read).ok().filter(|_| file.is_file())
}

/// Writes the albums into the library's albums file.
///
/// # Errors
///
/// Fails when the file cannot be written, or holds albums that cannot be
/// read, which saving would lose.
pub fn save_albums(root: &Path, albums: &Albums) -> io::Result<()> {
    let file = albums_file(root);
    record(&file, Albums::read)?;
    replace(&file, albums.to_json().as_bytes())
}

/// Where the record of albums shared through Google Drive is kept.
#[must_use]
pub fn shares_file(root: &Path) -> PathBuf {
    root.join(FOLDER).join(SHARES)
}

/// The albums shared through Google Drive; none if the file is missing or
/// cannot be read.
#[must_use]
pub fn load_shares(root: &Path) -> Shares {
    record(&shares_file(root), Shares::read).unwrap_or_default()
}

/// Writes the shared albums into the library's shares file.
///
/// # Errors
///
/// Fails when the file cannot be written, or holds shares that cannot be
/// read, which saving would lose.
pub fn save_shares(root: &Path, shares: &Shares) -> io::Result<()> {
    let file = shares_file(root);
    record(&file, Shares::read)?;
    replace(&file, shares.to_json().as_bytes())
}

#[cfg(test)]
pub(crate) mod tests {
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

    /// A JPEG header whose packet gives three stars and a tag.
    pub(crate) fn saying() -> Vec<u8> {
        let packet = xmp::write(None, &rated());
        let payload = [&b"http://ns.adobe.com/xap/1.0/\0"[..], packet.as_bytes()].concat();
        let length = u16::try_from(payload.len() + 2).expect("short").to_be_bytes();
        [&[0xFF, 0xD8, 0xFF, 0xE1][..], &length, &payload, &[0xFF, 0xDA]].concat()
    }

    #[test]
    fn a_photo_without_a_sidecar_says_what_it_holds_until_one_is_written() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("d.jpg"), saying()).expect("write");
        let said = sin_engine::said_in(&saying()).expect("said");
        let photo = Path::new("d.jpg");
        assert_eq!(read_meta_or(root.path(), photo, Some(&said)), rated());
        assert!(read_meta(root.path(), photo).is_empty(), "nothing said, nothing told");
        write_meta(root.path(), photo, &Meta::default()).expect("taken off");
        assert!(root.path().join("d.jpg.xmp").is_file(), "what was taken off stays off");
        assert!(read_meta_or(root.path(), photo, Some(&said)).is_empty());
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
    fn a_sidecar_that_cannot_be_read_is_never_written_over() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("a.jpg"), b"photo").expect("write");
        let latin = b"<x:xmpmeta xmlns:x='adobe:ns:meta/'>caf\xe9</x:xmpmeta>";
        for (name, copy) in [("a.jpg.xmp", 0), ("a.jpg.copy1.xmp", 1)] {
            fs::write(root.path().join(name), latin).expect("write");
            assert!(write_meta_of(root.path(), Path::new("a.jpg"), copy, &rated()).is_err());
            assert_eq!(fs::read(root.path().join(name)).expect("read"), latin);
        }
    }

    #[test]
    fn a_damaged_sidecar_keeps_every_byte_whatever_is_written() {
        let whole = xmp::write(None, &rated());
        let cut = whole.get(..whole.len() / 2).expect("cut").to_owned();
        let bare = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"/>"#.to_owned();
        let making = Making::default();
        for damaged in [cut, bare, "<a/>".to_owned(), "notes of mine".to_owned()] {
            let root = tempfile::tempdir().expect("temp");
            let (root, photo) = (root.path(), Path::new("a.jpg"));
            fs::write(root.join(photo), b"photo").expect("photo");
            let sidecars = [sidecar_of(root, photo), copy_sidecar(root, photo, 2)];
            for sidecar in &sidecars {
                fs::write(sidecar, &damaged).expect("written");
            }
            let tried = [
                write_meta(root, photo, &rated()),
                write_meta(root, photo, &Meta::default()),
                tell_making(root, photo, &making),
                write_meta_of(root, photo, 2, &rated()),
            ];
            for tried in tried {
                let why = tried.expect_err("refused").to_string();
                assert!(why.contains(".xmp is damaged"), "{why}");
            }
            let kept = sidecars.map(|sidecar| fs::read_to_string(sidecar).expect("read"));
            assert_eq!(kept, [damaged.clone(), damaged]);
        }
    }

    #[test]
    fn a_blank_sidecar_or_one_with_a_byte_order_mark_is_written() {
        let marked = format!("\u{feff}{}", xmp::write(None, &Meta::default()));
        for text in ["", " \n", &marked] {
            let root = tempfile::tempdir().expect("temp");
            let photo = Path::new("a.jpg");
            fs::write(root.path().join(photo), b"photo").expect("photo");
            fs::write(sidecar_of(root.path(), photo), text).expect("written");
            write_meta(root.path(), photo, &rated()).expect("written into");
            assert_eq!(read_meta(root.path(), photo), rated());
        }
    }

    #[test]
    fn a_virtual_copy_keeps_its_own_sidecar_even_when_it_says_nothing() {
        let root = tempfile::tempdir().expect("temp");
        fs::create_dir(root.path().join("trip")).expect("folder");
        fs::write(root.path().join("trip/a.jpg"), b"photo").expect("write");
        let photo = Path::new("trip/a.jpg");
        write_meta_of(root.path(), photo, 2, &Meta::default()).expect("empty copy");
        write_meta_of(root.path(), photo, 3, &rated()).expect("rated copy");
        write_meta_of(root.path(), photo, 0, &Meta::default()).expect("the photo");
        assert!(root.path().join("trip/a.jpg.copy2.xmp").is_file());
        assert!(!root.path().join("trip/a.jpg.xmp").exists());
        assert_eq!(read_meta_of(root.path(), photo, 3), rated());
        assert!(read_meta_of(root.path(), photo, 0).is_empty());
        let mut found = copies_in(root.path(), Path::new("trip"));
        found.sort();
        assert_eq!(found, [(photo.to_path_buf(), 2), (photo.to_path_buf(), 3)]);
        assert!(write_meta_of(root.path(), Path::new("gone.jpg"), 1, &rated()).is_err());
    }

    #[test]
    fn only_a_copy_sidecar_names_a_copy() {
        let named = |name: &'static str| copy_named(OsStr::new(name));
        assert_eq!(named("IMG_1.JPG.copy12.xmp"), Some(("IMG_1.JPG", 12)));
        for not in ["a.jpg.xmp", "a.jpg.copy0.xmp", "a.jpg.copy02.xmp", "a.jpg.copy.xmp"] {
            assert_eq!(named(not), None, "{not}");
        }
        for not in ["a.jpg.copy+2.xmp", ".copy2.xmp", "a.jpg.copy2.XMP", "a.jpg.copy99999.xmp"] {
            assert_eq!(named(not), None, "{not}");
        }
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("gone.jpg.copy1.xmp"), b"").expect("orphan");
        assert_eq!(copies_in(root.path(), Path::new("")), []);
        assert_eq!(copies_in(root.path(), Path::new("missing")), []);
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

    #[test]
    fn damaged_records_are_told_of_and_never_written_over() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(unread_records(root.path()), []);
        let (albums, shares) = (albums_file(root.path()), shares_file(root.path()));
        fs::create_dir(root.path().join(FOLDER)).expect("folder");
        fs::write(&albums, r#"{"albums": {"Trip": ["a."#).expect("cut short");
        fs::write(&shares, b"\xff").expect("garbage");
        let unread: Vec<_> = unread_records(root.path()).into_iter().map(|u| u.path).collect();
        assert_eq!(unread, [albums.clone(), shares.clone()]);
        assert!(save_albums(root.path(), &Albums::default()).is_err());
        assert!(save_shares(root.path(), &Shares::default()).is_err());
        assert_eq!(fs::read(&albums).expect("read"), br#"{"albums": {"Trip": ["a."#);
        assert_eq!(fs::read(&shares).expect("read"), b"\xff");
        fs::write(&albums, "\n").expect("blank");
        save_albums(root.path(), &Albums::default()).expect("nothing to lose");
    }

    #[test]
    fn shared_albums_are_kept_in_the_library_beside_the_albums() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(load_shares(root.path()), Shares::default());
        let mut shares = Shares::default();
        let people = ["ann@example.com".to_owned()].into();
        shares.set("Trip", sin_catalog::shares::Share::new(people, true));
        save_shares(root.path(), &shares).expect("save");
        assert_eq!(load_shares(root.path()), shares);
        assert_eq!(shares_file(root.path()).parent(), albums_file(root.path()).parent());
    }
}
