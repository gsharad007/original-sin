//! MP4 and `QuickTime` videos keep their packet in a `uuid` box of their own,
//! which players pass over.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use sin_catalog::{Making, xmp};

use super::avif::boxed;

/// The id of the `uuid` box that holds XMP, as its specification gives it.
const XMP: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];

/// Has a video just made say at its end how it was made, and gives whether
/// it does: other kinds than MP4 and `QuickTime` have no place for it, and
/// are left as they are.
///
/// # Errors
///
/// Fails when the video cannot be read or written.
pub fn tell(video: &Path, making: &Making) -> io::Result<bool> {
    let mut file = File::options().read(true).append(true).open(video)?;
    let mut start = Vec::new();
    (&mut file).take(8).read_to_end(&mut start)?;
    if start.get(4..) != Some(b"ftyp") {
        return Ok(false);
    }
    let packet = xmp::telling(None, making);
    let details = boxed(*b"uuid", &[&XMP, packet.as_bytes()].concat());
    file.write_all(&details.ok_or_else(|| io::Error::other("too much to say"))?)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_video_says_how_it_was_made_after_all_it_holds_if_its_kind_can() {
        let folder = tempfile::tempdir().expect("folder");
        let making = Making::new("slideshow", Vec::new()).with("Seconds", &4);
        let (mp4, avi) = (folder.path().join("a.mp4"), folder.path().join("a.avi"));
        let video = boxed(*b"ftyp", b"isom").expect("a box");
        fs::write(&mp4, &video).expect("mp4");
        fs::write(&avi, b"RIFF").expect("avi");
        assert_eq!((tell(&mp4, &making).ok(), tell(&avi, &making).ok()), (Some(true), Some(false)));
        let told = fs::read(&mp4).expect("read");
        assert!(told.starts_with(&video));
        assert_eq!(told[video.len() + 4..][..20], [&b"uuid"[..], &XMP].concat());
        assert_eq!(xmp::making_in(&told), Some(making));
        assert_eq!(fs::read(&avi).expect("read"), b"RIFF");
    }
}
