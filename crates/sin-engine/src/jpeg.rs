//! A JPEG's header: the segments before its picture, where its EXIF, XMP
//! and IPTC are kept. Reading only these keeps a JPEG with none of them
//! from being read to its end.

/// A JPEG's bytes from its start up to its picture, or nothing if the
/// bytes are no JPEG.
pub(crate) fn header(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut walk = Walk { bytes, at: 2 };
    while walk.next().is_some() {}
    Some(&bytes[..walk.at.min(bytes.len())])
}

/// Each segment of a header, by its marker, with what it holds.
pub(crate) fn segments(header: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    Walk { bytes: header, at: 2 }
}

/// A walk from segment to segment, which stops at the picture. Stray bytes
/// between segments are passed over, as readers do.
struct Walk<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Iterator for Walk<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let stray = self.bytes.get(self.at..)?.iter().position(|&b| b == 0xFF)?;
            let at = self.at + stray;
            let marker = *self.bytes.get(at + 1)?;
            match marker {
                0xFF => self.at = at + 1,
                0xDA | 0xD9 => {
                    self.at = at;
                    return None;
                }
                0x00 | 0x01 | 0xD0..=0xD7 => self.at = at + 2,
                _ => {
                    let &[high, low] = self.bytes.get(at + 2..at + 4)? else { return None };
                    let length = usize::from(u16::from_be_bytes([high, low]));
                    let end = (at + 2 + length).min(self.bytes.len());
                    self.at = end.max(at + 4);
                    return Some((marker, self.bytes.get(at + 4..end).unwrap_or_default()));
                }
            }
        }
    }
}

/// The TIFF data of a JPEG header's EXIF segment, if it has one.
pub(crate) fn exif(header: &[u8]) -> Option<&[u8]> {
    segments(header).find_map(|(marker, payload)| {
        (marker == 0xE1).then(|| payload.strip_prefix(b"Exif\0\0")).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_ends_where_the_picture_starts_and_gives_its_segments() {
        let bytes = [
            &[0xFF, 0xD8, 0xFF, 0xFF, 0xE0, 0x00, 0x04, 1, 2][..],
            &[0xFF, 0xE1, 0x00, 0x0A][..],
            b"Exif\0\0II",
            &[0xFF, 0xDA, 0x00, 0x02, 9, 9, 0xFF, 0xE1, 0x00, 0x02],
        ]
        .concat();
        let header = header(&bytes).expect("a JPEG");
        assert_eq!(header.len(), 21);
        let found: Vec<(u8, &[u8])> = segments(header).collect();
        assert_eq!(found, [(0xE0, &[1, 2][..]), (0xE1, &b"Exif\0\0II"[..])]);
        assert_eq!(exif(header), Some(&b"II"[..]));
        assert_eq!(super::header(b"PNG"), None);
    }

    #[test]
    fn broken_headers_end_early_and_stray_bytes_are_passed_over() {
        for bytes in [&[0xFF, 0xD8, 0xFF][..], &[0xFF, 0xD8, 0xFF, 0xE1, 0x00], &[0xFF, 0xD8, 1]] {
            let header = header(bytes).expect("a JPEG");
            assert_eq!(segments(header).count(), 0, "{bytes:?}");
        }
        let stray = [0xFF, 0xD8, 0, 0, 0xFF, 0xE1, 0x00, 0x03, 5, 0xFF, 0xDA];
        let walked = header(&stray).expect("a JPEG");
        assert_eq!(walked.len(), 9);
        assert_eq!(segments(walked).collect::<Vec<_>>(), [(0xE1, &[5][..])]);
        let short = [0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x01, 0xFF, 0xE2, 0x00, 0x03, 7];
        let found: Vec<(u8, &[u8])> = segments(header(&short).expect("a JPEG")).collect();
        assert_eq!(found, [(0xE1, &[][..]), (0xE2, &[7][..])]);
    }
}
