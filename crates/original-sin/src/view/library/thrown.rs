//! Photos a phone threw away whose files are still in the library: what is
//! offered for them, and what is said of each.

use eframe::egui;
use sin_catalog::{Collection, Entry};

use crate::app::Msg;
use crate::app::library::{Library, organise};

const PUT_BACK: &str = "Put back\u{2026}";
const LOST: &str = "Choose those kept nowhere else";
const LOST_HOVER: &str = "Your phone threw these away, but their files are still here. This \
    chooses those no other photo in the library is a copy of.";
const BACK_HOVER: &str = "Brings the chosen photos back among the others, under their earlier \
    names. It asks first.";

/// While they are shown: choosing those that would be lost, and putting
/// chosen ones back.
pub(super) fn offered(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    if library.collection != Collection::Trashed {
        return Vec::new();
    }
    let lost = ui.small_button(LOST).on_hover_text(LOST_HOVER).clicked();
    let back = ui.small_button(PUT_BACK).on_hover_text(BACK_HOVER).clicked();
    let lost = lost.then(|| organise::Msg::ChooseLost.into());
    lost.into_iter().chain(back.then(|| organise::Msg::PutBack.into())).collect()
}

/// Whether the library still has a thrown-away photo in use, and where.
pub(super) fn said(library: &Library, at: usize, entry: &Entry) -> Option<String> {
    let kept = |kept: &Entry| format!("Thrown away; also kept as {}", kept.path().display());
    let nowhere = || "Thrown away, and kept nowhere else".to_owned();
    entry.is_trashed().then(|| library.catalog.still_kept(at).map_or_else(nowhere, kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::{entry, opened};

    #[test]
    fn a_thrown_away_photo_says_whether_it_is_kept_elsewhere() {
        let photo = entry("a.jpg", "2024:03:01 10:00:00");
        let mut same = entry(".trashed-1700000000-a.jpg", "2024:03:01 10:00:00");
        same.facts.content = photo.facts.content;
        let library = opened(vec![photo, same, entry(".trashed-1700000000-b.jpg", "")]);
        let told = |name: &str| {
            let at = library.catalog.find(std::path::Path::new(name)).expect("there");
            said(&library, at, library.catalog.get(at).expect("there"))
        };
        assert_eq!(told("a.jpg"), None);
        let kept = told(".trashed-1700000000-a.jpg");
        assert_eq!(kept.as_deref(), Some("Thrown away; also kept as a.jpg"));
        let lost = told(".trashed-1700000000-b.jpg");
        assert_eq!(lost.as_deref(), Some("Thrown away, and kept nowhere else"));
    }
}
