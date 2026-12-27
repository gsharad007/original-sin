//! Which files the list shows, by the words typed.

use sin_core::Facts;
use sin_engine::Scan;

use super::Findings;
use crate::model::Filter;
use crate::text;

/// What a file in Google's bin is found by.
const BINNED: &str = "in google's bin";

/// What each Takeout file can be found by, in small letters: its folders
/// and name, its day and what that rests on, its camera, its albums, and
/// whether it is a photo or a video and in Google's bin.
#[derive(Debug)]
pub(super) struct Words(Vec<String>);

impl Words {
    pub(super) fn of(scan: &Scan) -> Self {
        Self(scan.takeout.iter().map(|facts| words_of(facts, scan)).collect())
    }

    /// Whether the file at a place is of all the words of `narrow`.
    pub(super) fn holding(&self, narrow: &str) -> impl Fn(usize) -> bool {
        let wanted: Vec<String> = narrow.split_whitespace().map(str::to_lowercase).collect();
        move |at| {
            let words = self.0.get(at).map_or("", String::as_str);
            wanted.iter().all(|word| words.contains(word))
        }
    }
}

fn words_of(facts: &Facts, scan: &Scan) -> String {
    let kind = if facts.is_photo() { "photo" } else { "video" };
    let path = facts.path().to_string_lossy();
    let day = facts.calendar_date().map(|date| date.to_string()).unwrap_or_default();
    let camera = facts.camera.as_ref().map_or("", |camera| camera.name());
    let extras = scan.keepsakes.brought.get(facts.path());
    let binned = if extras.is_some_and(|extras| extras.is_trashed) { BINNED } else { "" };
    let dated = text::date_source(facts.dated());
    let albums = extras.into_iter().flat_map(|extras| &extras.albums).map(String::as_str);
    let words: Vec<&str> =
        [&path, day.as_str(), camera, kind, binned, dated].into_iter().chain(albums).collect();
    words.join("\n").to_lowercase()
}

impl Findings {
    /// Where the files the list shows are among the judgements.
    pub(super) fn listed(&self, filter: Filter) -> Vec<usize> {
        let judgements = self.scan.judgements.iter().enumerate();
        let named = self.shelves.words.holding(&self.narrow);
        let admitted = judgements.filter(|(at, j)| filter.admits(j) && named(*at));
        admitted.map(|(index, _)| index).collect()
    }

    pub(super) fn narrowed(self, narrow: String) -> Self {
        let filter = self.filter;
        Self { narrow, ..self }.filtered(filter)
    }
}
