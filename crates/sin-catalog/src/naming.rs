//! File names for exported copies: `{date}_{name}`, `Trip-{seq}` and so on.

use crate::entry::Entry;
use crate::when::When;

/// The words a naming pattern may hold, each replaced by the photo's own.
pub const TOKENS: [&str; 6] = ["{name}", "{date}", "{time}", "{seq}", "{camera}", "{rating}"];

fn safe(text: &str) -> String {
    text.chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_matches(['.', ' '])
        .to_owned()
}

fn clock(entry: &Entry) -> String {
    entry
        .moment()
        .filter(|_| entry.roughly().is_none())
        .map(|seconds| {
            let day = seconds.rem_euclid(86_400);
            format!("{:02}{:02}{:02}", day / 3600, day % 3600 / 60, day % 60)
        })
        .unwrap_or_default()
}

fn date(entry: &Entry) -> String {
    let roughly = entry.roughly().and_then(When::short);
    roughly.or_else(|| entry.iso_date()).unwrap_or_else(|| "undated".to_owned())
}

/// The export file name for `entry`, numbered `sequence` within its batch.
/// A virtual copy's `{name}` says which copy it is, so it never takes its
/// photo's name.
#[must_use]
pub fn file_name(template: &str, entry: &Entry, sequence: usize, extension: &str) -> String {
    let stem =
        entry.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = if entry.is_copy() { format!("{stem} (copy {})", entry.copy) } else { stem };
    let filled = template
        .replace("{name}", &stem)
        .replace("{date}", &date(entry))
        .replace("{time}", &clock(entry))
        .replace("{seq}", &format!("{sequence:04}"))
        .replace("{camera}", entry.camera_name().unwrap_or("camera"))
        .replace("{rating}", &entry.meta.rating.stars().to_string());
    let filled = safe(&filled);
    let filled = if filled.is_empty() { safe(&stem) } else { filled };
    format!("{filled}.{extension}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};

    use super::*;
    use crate::meta::Meta;

    fn entry(local: Option<&str>) -> Entry {
        let facts = Facts {
            local: local.and_then(LocalSecond::parse_exif),
            ..Facts::bare(
                PathBuf::from("a/IMG_7.JPG"),
                MediaKind::Photo,
                ContentHash::from_bytes([0; 32]),
            )
        };
        Entry::new(facts, Meta::default())
    }

    #[test]
    fn every_token_is_filled_in() {
        let entry = entry(Some("2024:03:15 09:08:07"));
        assert_eq!(
            file_name("{date}_{time}_{name}", &entry, 3, "jpg"),
            "2024-03-15_090807_IMG_7.jpg"
        );
        assert_eq!(
            file_name("Trip-{seq} {camera} {rating}", &entry, 12, "png"),
            "Trip-0012 camera 0.png"
        );
    }

    #[test]
    fn a_date_known_only_roughly_names_no_more_than_that() {
        let mut entry = entry(Some("2024:03:15 09:08:07"));
        entry.meta.taken = crate::when::said("June 1987");
        assert_eq!(file_name("{date} {time}{name}", &entry, 1, "jpg"), "1987-06 IMG_7.jpg");
        entry.meta.taken = crate::when::said("1980s");
        assert_eq!(file_name("{date} {name}", &entry, 1, "jpg"), "1980-1989 IMG_7.jpg");
    }

    #[test]
    fn unsafe_characters_and_empty_results_are_handled() {
        let entry = entry(None);
        assert_eq!(file_name("a/b:c {date}", &entry, 1, "jpg"), "a_b_c undated.jpg");
        assert_eq!(file_name("...", &entry, 1, "jpg"), "IMG_7.jpg");
        assert_eq!(file_name("{time}", &entry, 1, "jpg"), "IMG_7.jpg");
    }

    #[test]
    fn a_virtual_copy_is_named_apart_from_its_photo() {
        let copy = entry(None).copied(2, Meta::default());
        assert_eq!(file_name("{name}", &copy, 1, "jpg"), "IMG_7 (copy 2).jpg");
        assert_eq!(file_name("{time}", &copy, 1, "jpg"), "IMG_7 (copy 2).jpg");
    }
}
