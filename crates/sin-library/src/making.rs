//! How a file this app made was made, as the file itself or the sidecar
//! beside it says.

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use sin_catalog::{Making, xmp};
use sin_core::MediaKind;

use crate::sidecar::sidecar_of;

/// How much of a video's end is looked through for how it was made.
pub(crate) const TAIL: u64 = 4 << 20;

/// What a file this app made says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// How it was made.
    pub making: Making,
    /// The packet it was given besides, if any: its caption, say.
    pub said: Option<String>,
}

/// How the file at `path` was made, if it or its sidecar says so.
///
/// # Errors
///
/// Fails when the file cannot be read.
pub fn told(path: &Path) -> io::Result<Option<Told>> {
    let bytes = telling_part(path)?;
    let folder = path.parent().unwrap_or(path);
    Ok(told_by(&bytes, (folder, path.file_name().unwrap_or_default().as_ref())))
}

/// The same, by what was read of the file, which is in the library.
pub(crate) fn told_by(bytes: &[u8], (root, relative): (&Path, &Path)) -> Option<Told> {
    let own = xmp::told_in(bytes).map(Cow::into_owned);
    let beside = || fs::read_to_string(sidecar_of(root, relative)).ok();
    let making = own.as_deref().and_then(xmp::making).or_else(|| xmp::making(&beside()?))?;
    Some(Told { making, said: own.as_deref().and_then(xmp::untold) })
}

/// Whether the file is a video by its name.
pub(crate) fn is_video(path: &Path) -> bool {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    MediaKind::from_extension(extension) == Some(MediaKind::Video)
}

/// What of a file may say how it was made: the end of a video, and all of
/// any other.
pub(crate) fn telling_part(path: &Path) -> io::Result<Vec<u8>> {
    if is_video(path) { end_of(path) } else { fs::read(path) }
}

/// The last of a file, or all of a short one.
fn end_of(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(file.metadata()?.len().saturating_sub(TAIL)))?;
    let mut end = Vec::new();
    file.read_to_end(&mut end)?;
    Ok(end)
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Meta, Original};

    use super::*;
    use crate::tell_making;

    #[test]
    fn a_file_or_its_sidecar_tells_how_it_was_made_and_what_else_it_says() {
        let root = tempfile::tempdir().expect("temp");
        let at = |name: &str| root.path().join(name);
        let content = sin_engine::hash_of(b"an original");
        let making = Making::new("copy", vec![Original::whole(Path::new("a.jpg"), content)]);
        let meta = Meta { caption: Some("Rome".into()), ..Meta::default() };
        let said = xmp::write(None, &meta);
        fs::write(at("a.png"), xmp::telling(Some(&said), &making)).expect("copy");
        fs::write(at("clip.avi"), b"RIFF").expect("video");
        tell_making(root.path(), Path::new("clip.avi"), &making).expect("sidecar");
        fs::write(at("plain.jpg"), said).expect("photo");
        let copy = told(&at("a.png")).expect("read").expect("told");
        assert_eq!((&copy.making, copy.said.map(|said| xmp::read(&said))), (&making, Some(meta)));
        let clip = Told { making, said: None };
        assert_eq!(told(&at("clip.avi")).expect("read"), Some(clip));
        assert_eq!(told(&at("plain.jpg")).expect("read"), None);
        assert!(told(&at("gone.jpg")).is_err());
    }

    #[test]
    fn only_the_end_of_a_long_video_is_read() {
        let root = tempfile::tempdir().expect("temp");
        let tail = usize::try_from(TAIL).expect("small");
        let long = [&vec![0; 9][..], &vec![1; tail]].concat();
        let read = |name: &str, bytes: &[u8]| {
            fs::write(root.path().join(name), bytes).expect("write");
            telling_part(&root.path().join(name)).expect("read")
        };
        assert!(read("long.mp4", &long) == vec![1; tail]);
        assert_eq!(read("short.mp4", b"short"), b"short");
        assert!(read("photo.jpg", &long) == long);
    }
}
