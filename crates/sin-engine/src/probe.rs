use std::io::{self, Cursor, Read};

use exif::{In, Tag, Value};
use sin_core::{Camera, ContentHash, Dimensions, Facts, LocalSecond};

use crate::listing::Item;

const MAX_PHOTO_BYTES: u64 = 268_435_456;
const CHUNK_BYTES: usize = 262_144;

pub(crate) fn hash_and_keep(
    reader: &mut dyn Read,
    keep: bool,
) -> io::Result<(ContentHash, Option<Vec<u8>>)> {
    let mut hasher = blake3::Hasher::new();
    let mut kept = keep.then(Vec::new);
    let mut chunk = vec![0u8; CHUNK_BYTES];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        if let Some(buffer) = kept.as_mut() {
            buffer.extend_from_slice(&chunk[..read]);
        }
    }
    Ok((ContentHash::from_bytes(*hasher.finalize().as_bytes()), kept))
}

pub(crate) fn keeps_in_memory(item: &Item) -> bool {
    item.kind == sin_core::MediaKind::Photo && item.bytes <= MAX_PHOTO_BYTES
}

pub(crate) fn describe(item: &Item, content: ContentHash, bytes: Option<&[u8]>) -> Facts {
    let exif = bytes.and_then(read_exif);
    let length = bytes.map_or(item.bytes, |kept| kept.len() as u64);
    Facts {
        bytes: length,
        local: exif
            .as_ref()
            .and_then(|e| ascii(e, Tag::DateTimeOriginal))
            .and_then(|t| LocalSecond::parse_exif(&t)),
        shape: bytes.and_then(dimensions),
        camera: exif.as_ref().and_then(|e| ascii(e, Tag::Model)).and_then(|m| Camera::parse(&m)),
        ..Facts::bare(item.relative.clone(), item.kind, content)
    }
}

pub(crate) fn has_readable_exif(bytes: &[u8]) -> bool {
    read_exif(bytes).is_some()
}

pub(crate) fn has_any_exif(bytes: &[u8]) -> bool {
    read_exif(bytes).is_some_and(|exif| exif.fields().next().is_some())
}

fn dimensions(bytes: &[u8]) -> Option<Dimensions> {
    let size = imagesize::blob_size(bytes).ok()?;
    Dimensions::try_new(u32::try_from(size.width).ok()?, u32::try_from(size.height).ok()?)
}

fn read_exif(bytes: &[u8]) -> Option<exif::Exif> {
    exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()
}

fn ascii(exif: &exif::Exif, tag: Tag) -> Option<String> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => {
            parts.first().map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_core::MediaKind;

    use super::*;

    fn item(kind: MediaKind, bytes: u64) -> Item {
        Item {
            relative: PathBuf::from("a"),
            kind,
            folder: PathBuf::new(),
            bytes,
            modified: None,
            crc: 0,
        }
    }

    #[test]
    fn photos_up_to_the_limit_are_kept_in_memory() {
        assert!(keeps_in_memory(&item(MediaKind::Photo, 0)));
        assert!(keeps_in_memory(&item(MediaKind::Photo, MAX_PHOTO_BYTES)));
        assert!(!keeps_in_memory(&item(MediaKind::Photo, MAX_PHOTO_BYTES + 1)));
    }

    #[test]
    fn videos_are_never_kept_in_memory() {
        assert!(!keeps_in_memory(&item(MediaKind::Video, 10)));
    }

    #[test]
    fn hashing_keeps_the_bytes_only_when_asked() {
        let data = vec![7u8; CHUNK_BYTES * 2 + 5];
        let (hash, kept) = hash_and_keep(&mut data.as_slice(), true).expect("read");
        assert_eq!(kept.as_deref(), Some(data.as_slice()));
        assert_eq!(hash, ContentHash::from_bytes(*blake3::hash(&data).as_bytes()));
        assert_eq!(hash_and_keep(&mut data.as_slice(), false).expect("read").1, None);
    }

    #[test]
    fn a_description_without_bytes_trusts_the_listing_size() {
        let facts = describe(&item(MediaKind::Video, 1234), ContentHash::from_bytes([1; 32]), None);
        assert_eq!(facts.bytes, 1234);
        assert!(facts.shape.is_none() && facts.camera.is_none() && facts.local.is_none());
    }
}
