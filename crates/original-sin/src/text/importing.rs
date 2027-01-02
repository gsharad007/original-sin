//! What is said of an import and of the versions it compares.

use sin_core::Dated;
use sin_engine::{Parts, Reuse};

use super::count;

/// The most missing zips named at once.
const NAMED: usize = 8;

/// Which zips of an export would be compared, and which are not there.
pub(crate) fn parts(parts: &Parts, is_together: bool) -> String {
    let zips = count(parts.zips.len());
    let told = if is_together {
        format!("All {zips} zips of this export are compared together.")
    } else {
        format!("Only this one of the export's {zips} zips: photos and their details may be apart.")
    };
    told + &absent(&parts.missing)
}

fn absent(missing: &[u32]) -> String {
    let numbers: Vec<String> = missing.iter().take(NAMED).map(ToString::to_string).collect();
    let more = if missing.len() > NAMED { " and more" } else { "" };
    match numbers.as_slice() {
        [] => String::new(),
        [one] => format!(" Zip {one} is not in the folder."),
        many => format!(" Zips {}{more} are not in the folder.", many.join(", ")),
    }
}

/// How many files were read, and how many were still as when read before.
pub(crate) fn reading(reuse: &Reuse) -> String {
    let altered = match reuse.altered.len() {
        0 => String::new(),
        some => format!(", {} changed without showing it", count(some)),
    };
    format!("{} read, {} unchanged since last time{altered}", count(reuse.read), count(reuse.kept))
}

/// What a date rests on.
pub(crate) const fn date_source(dated: Dated) -> &'static str {
    match dated {
        Dated::Itself => "date from the camera",
        Dated::Zone => "date from the file, time zone guessed",
        Dated::Google => "date from Google",
        Dated::Name => "date from the file's name",
        Dated::Changed => "date the file was changed",
        Dated::Unknown => "date unknown",
    }
}

/// Whether one is clearly sharper than the other: by a quarter.
pub(crate) const fn is_sharper(sharp: u32, other: u32) -> bool {
    sharp > other.saturating_add(other / 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zips_of_an_export_are_told_with_those_missing() {
        let of = |missing: Vec<u32>| Parts { zips: vec!["a".into(), "b".into()], missing };
        let all = "All 2 zips of this export are compared together.";
        assert_eq!(parts(&of(vec![]), true), all);
        assert_eq!(parts(&of(vec![7]), true), format!("{all} Zip 7 is not in the folder."));
        let two = parts(&of(vec![7, 9]), false);
        assert!(
            two.starts_with("Only this one") && two.ends_with(" Zips 7, 9 are not in the folder.")
        );
        let missing: Vec<u32> = (1..).take(NAMED).collect();
        assert!(!absent(&missing).contains("and more"));
        assert!(absent(&[missing.as_slice(), &[99]].concat()).contains(" and more are not"));
    }

    #[test]
    fn each_source_of_a_date_has_words_of_its_own() {
        let sources = [
            Dated::Itself,
            Dated::Zone,
            Dated::Google,
            Dated::Name,
            Dated::Changed,
            Dated::Unknown,
        ];
        let said: std::collections::BTreeSet<_> = sources.into_iter().map(date_source).collect();
        assert_eq!(said.len(), sources.len());
        assert_eq!(date_source(Dated::Google), "date from Google");
    }

    #[test]
    fn what_was_read_is_told_with_what_changed_unseen() {
        let reuse = |altered| Reuse { kept: 1200, read: 3, altered };
        assert_eq!(reading(&reuse(vec![])), "3 read, 1,200 unchanged since last time");
        let changed = "3 read, 1,200 unchanged since last time, 1 changed without showing it";
        assert_eq!(reading(&reuse(vec!["a".into()])), changed);
    }

    #[test]
    fn sharper_is_by_more_than_a_quarter() {
        assert!(is_sharper(126, 100) && !is_sharper(125, 100));
    }
}
