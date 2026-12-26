//! When a photo was taken, for every program and for this one.

use super::*;

/// The packet for a photo dated so, and what it reads back as.
fn dated(said: &str) -> (String, Option<String>) {
    let written = write(None, &Meta { taken: crate::when::said(said), ..Meta::default() });
    let taken = read(&written).taken.map(|when| when.to_string());
    (written, taken)
}

#[test]
fn a_date_known_only_roughly_is_written_for_others_as_far_as_they_can_read_it() {
    let (written, taken) = dated("June 1987");
    assert!(written.contains("DateTimeOriginal=\"1987-06\"") && !written.contains("sin:Taken"));
    assert_eq!(taken.as_deref(), Some("June 1987"));
    let (written, taken) = dated("1980s");
    assert!(!written.contains("DateTimeOriginal"), "{written}");
    assert_eq!(taken.as_deref(), Some("1980s"));
    let fixed = dated("Summer 1987").0.replace("\"1987\"", "\"1987-07-02T10:00:00\"");
    let taken = read(&fixed).taken.and_then(crate::when::When::moment);
    assert!(taken.is_some(), "another program knows the moment by now");
}
