use sin_core::Layout;
use sin_engine::{Phase, Thoroughness};

use crate::model::{Brings, Summary};

mod importing;
pub(crate) use importing::{date_source, is_sharper, parts, reading};

pub(crate) const TITLE: &str = "Original Sin";
pub(crate) const LIBRARY_TITLE: &str = "Your library";
pub(crate) const LIBRARY_HINT: &str =
    "The folder your photos live in. Importing only ever adds to it.";
pub(crate) const TAKEOUT_TITLE: &str = "Import from";
pub(crate) const TAKEOUT_HINT: &str = "Any folder, or a Google Takeout zip. It is only ever read, and \
        photos you already have are skipped.";
pub(crate) const DROP_HERE: &str = "or drop a folder here";
pub(crate) const BROWSE: &str = "Choose folder\u{2026}";
pub(crate) const BROWSE_ZIP: &str = "Choose zip\u{2026}";
pub(crate) const SCAN: &str = "Find new photos";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const CANCELLING: &str = "Cancelling...";
pub(crate) const OVERLAP: &str = "The two folders must not contain one another.";
pub(crate) const KEEP_ORIGINAL: &str = "Keep my original";
pub(crate) const IMPORT_THIS: &str = "Import this one";
pub(crate) const SKIP_FOR_NOW: &str = "Skip for now";
pub(crate) const KEEP_ALL: &str = "Keep all my originals";
pub(crate) const IMPORT_ALL: &str = "Import all of these";
pub(crate) const IMPORT_RICHER: &str = "Import those of higher quality";
pub(crate) const KEEP_SAME: &str = "Keep mine where the new one is no better";
pub(crate) const DETAILS_KEPT: &str = "had their capture time, place or caption kept beside them";
pub(crate) const YOUR_ORIGINAL: &str = "Your original";
pub(crate) const BETTER_ONE: &str = "The better version, also in this import";
pub(crate) const FROM_TAKEOUT: &str = "The new copy";
pub(crate) const ALL_SETTLED: &str = "All decided.";
pub(crate) const NONE_LISTED: &str = "Nothing left to decide in this list.";
pub(crate) const NO_PREVIEW: &str = "No preview for this format";
pub(crate) const EXPORT: &str = "Save a report\u{2026}";
pub(crate) const NOTHING_DELETED: &str =
    "The photos were only copied. Nothing was moved or deleted.";
pub(crate) const BACK: &str = "Start over";
pub(crate) const OPEN_LIBRARY: &str = "Open folder";
pub(crate) const SHOW_NEW: &str = "Show the new photos";
pub(crate) const SCAN_AGAIN: &str = "Import more";
pub(crate) const STEPS: [&str; 4] = ["Choose", "Compare", "Check", "Copy"];
pub(crate) const DRIVE_FIRST: &str = "To upload or share albums, first add your Google client under \
        Import \u{203a} Google Drive. You will be asked to sign in when the work starts.";

pub(crate) fn photos(count: usize) -> String {
    if count == 1 { "1 photo".to_owned() } else { format!("{} photos", self::count(count)) }
}

/// What an import adds besides photos, as `12 albums, 1 person and 55
/// favourites`; nothing if it adds none.
pub(crate) fn brings(brings: Brings) -> Option<String> {
    let counts = [
        some(brings.albums, "album", "albums"),
        some(brings.people, "person", "people"),
        some(brings.favorites, "favourite", "favourites"),
        some(brings.details, "photo's details", "photos' details"),
        some(brings.rejected, "rejected mark", "rejected marks"),
    ];
    together(&counts.into_iter().flatten().collect::<Vec<_>>())
}

/// How many files a run that ended early did not copy, and why it ended;
/// nothing if it reached them all.
pub(crate) fn left_out(summary: Summary) -> Option<String> {
    let why = if summary.full { "the disk is full" } else { "the run was cancelled" };
    let left = (summary.left_out > 0).then(|| photos(summary.left_out));
    left.map(|left| format!("{left} not copied because {why}"))
}

/// These after one another, as `a, b and c`; nothing if there are none.
fn together(said: &[String]) -> Option<String> {
    let (last, rest) = said.split_last()?;
    Some(if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) })
}

/// So many of something, or nothing if none.
fn some(many: usize, one: &str, more: &str) -> Option<String> {
    (many > 0).then(|| format!("{} {}", count(many), if many == 1 { one } else { more }))
}

/// A count with its thousands set apart: 20,000.
pub(crate) fn count(count: usize) -> String {
    let digits = count.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

pub(crate) fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let steps = std::iter::successors(Some(u128::from(bytes) * 10), |tenths| Some(tenths / 1024));
    let (tenths, unit) =
        steps.zip(UNITS).take_while(|(tenths, _)| *tenths >= 10).last().unwrap_or((0, "B"));
    if unit == "B" {
        format!("{bytes} B")
    } else {
        format!("{}.{} {unit}", tenths / 10, tenths % 10)
    }
}

pub(crate) const fn layout_name(layout: Layout) -> &'static str {
    match layout {
        Layout::YearDay => "2024 / 2024-03-15",
        Layout::YearMonth => "2024 / 2024-03",
        Layout::Year => "2024",
        Layout::Day => "2024-03-15",
    }
}

pub(crate) const fn depth_name(depth: Thoroughness) -> &'static str {
    match depth {
        Thoroughness::Quick => "Quick: identical files and same shots",
        Thoroughness::Deep => "Deep: also compare how photos look (slower)",
    }
}

pub(crate) const fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Listing => "Finding photos",
        Phase::ReadingLibrary => "Reading your library",
        Phase::ReadingTakeout => "Reading the new photos",
        Phase::Comparing => "Comparing",
        Phase::Looking => "Comparing how photos look",
        Phase::Copying => "Copying",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_naturally() {
        let shown: Vec<_> = [0, 552, 1024, 578_000, 3_221_225_472].map(human_bytes).into();
        assert_eq!(shown, ["0 B", "552 B", "1.0 KB", "564.4 KB", "3.0 GB"]);
    }

    #[test]
    fn every_layout_depth_and_phase_has_its_own_name() {
        let layouts = Layout::ALL.map(layout_name);
        let depths = [Thoroughness::Quick, Thoroughness::Deep].map(depth_name);
        let phases = [
            Phase::Listing,
            Phase::ReadingLibrary,
            Phase::ReadingTakeout,
            Phase::Comparing,
            Phase::Looking,
            Phase::Copying,
        ]
        .map(phase_name);
        for names in [&layouts[..], &depths[..], &phases[..]] {
            let unique: std::collections::BTreeSet<_> = names.iter().collect();
            assert_eq!(unique.len(), names.len());
        }
    }

    #[test]
    fn what_comes_with_photos_reads_as_a_sentence() {
        let said = |albums, people, favorites| {
            brings(Brings { albums, people, favorites, ..Brings::default() })
        };
        assert_eq!(said(0, 0, 0), None);
        assert_eq!(said(1, 0, 0).as_deref(), Some("1 album"));
        assert_eq!(said(0, 1, 2).as_deref(), Some("1 person and 2 favourites"));
        let details = |details| brings(Brings { details, ..Brings::default() });
        assert_eq!(details(1).as_deref(), Some("1 photo's details"));
        assert_eq!(details(3).as_deref(), Some("3 photos' details"));
        let all = said(1200, 2, 1);
        assert_eq!(all.as_deref(), Some("1,200 albums, 2 people and 1 favourite"));
    }

    #[test]
    fn counts_are_pluralised() {
        assert_eq!((photos(1), photos(2)), ("1 photo".to_owned(), "2 photos".to_owned()));
        assert_eq!(photos(20_000), "20,000 photos");
        let counts = [0, 999, 1000, 12_345, 1_234_567].map(count);
        assert_eq!(counts, ["0", "999", "1,000", "12,345", "1,234,567"]);
    }
}
