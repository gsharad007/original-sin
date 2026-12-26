//! Copies, look-alikes and bursts as the grid shows them: what is said over
//! each group and on each photo, and what the row above offers.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui;
use sin_catalog::{Collection, Kin, Likeness};

use super::steady_menu;
use crate::app::Msg;
use crate::app::library::{Library, alikes};
use crate::text;

/// What asks to reject the spare copies, in the row above and the finder.
pub(super) const SPARES: &str = "Reject the spare copies\u{2026}";

/// How many photos of one group are shown in a row, and what to say over
/// them.
pub(super) type Run = (usize, Arc<str>);

/// The groups the photos are shown in, if they are.
pub(super) fn runs(library: &Library) -> Option<Vec<Run>> {
    let groups = library.catalog.groups(&library.collection)?;
    let numbered = groups.iter().zip(0_usize..);
    let group_of: HashMap<usize, usize> = numbered
        .flat_map(|(group, number)| group.iter().map(move |&member| (member, number)))
        .collect();
    let together = |a: &usize, b: &usize| group_of.get(a) == group_of.get(b);
    let shown = library.shown.chunk_by(together);
    Some(shown.map(|run| (run.len(), said_over(library, run).into())).collect())
}

fn said_over(library: &Library, run: &[usize]) -> String {
    if library.collection == Collection::Bursts {
        return format!("Burst of {}", text::photos(run.len()));
    }
    let kin = library.catalog.copies().least(run).map_or("On its own", group_name);
    let said = format!("{kin} \u{b7} {}", text::photos(run.len()));
    said + &spare(library, run).unwrap_or_default()
}

/// How many of these are spare copies, and the room they take.
fn spare(library: &Library, run: &[usize]) -> Option<String> {
    let spare = |at: usize| library.kin_shown(at).filter(|kin| kin.is_spare());
    let size = |&at: &usize| spare(at).and_then(|_| Some(library.catalog.get(at)?.facts.bytes));
    let sizes: Vec<u64> = run.iter().filter_map(size).collect();
    let bytes = text::human_bytes(sizes.iter().sum());
    (!sizes.is_empty()).then(|| format!(" \u{b7} {} spare, {bytes}", sizes.len()))
}

/// What is said over a group whose photos are this at the least, and on a
/// photo that is this to a better one.
const WORDS: [(Kin, &str, &str); 7] = [
    (Kin::Same, "Identical files", "Identical"),
    (Kin::Details, "The same picture", "Same picture"),
    (Kin::Smaller, "Smaller copies", "Smaller"),
    (Kin::Resaved, "Saved again", "Resaved"),
    (Kin::Edited, "Edited", "Edited"),
    (Kin::Alike, "Look-alikes", "Alike"),
    (Kin::Again, "The same scene", "Shot again"),
];

fn group_name(kin: Kin) -> &'static str {
    WORDS.into_iter().find(|(named, ..)| *named == kin).map_or("Look-alikes", |(_, group, _)| group)
}

/// What is said on a photo of what it is to a better one.
pub(super) fn mark(kin: Kin) -> &'static str {
    WORDS.into_iter().find(|(named, ..)| *named == kin).map_or("Alike", |(.., mark)| mark)
}

const fn likeness_name(likeness: Likeness) -> (&'static str, &'static str) {
    match likeness {
        Likeness::Exact => ("The same picture", "Only files that hold exactly the same picture."),
        Likeness::Close => ("Nearly the same", "Also pictures that were saved again or resized."),
        Likeness::Usual => ("Look alike", "Also pictures that look alike, and scenes shot again."),
        Likeness::Loose => ("Somewhat alike", "Also pictures that are only much like each other."),
    }
}

/// While copies are shown: how alike they must be, and letting the spare
/// ones go.
pub(super) fn offered(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    if library.collection != Collection::Duplicates {
        return Vec::new();
    }
    let picked = steady_menu(ui, "How alike", |ui| likeness(library, ui)).flatten();
    let hover = "Marks as rejected each photo that is the same file as a better one, or holds \
                    the same picture. It asks first, and deletes nothing.";
    let spares = ui.small_button(SPARES).on_hover_text(hover).clicked();
    picked.into_iter().chain(spares.then(|| alikes::Msg::AskSpares.into())).collect()
}

fn likeness(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let picked = Likeness::ALL.into_iter().filter(|&likeness| {
        let (name, hover) = likeness_name(likeness);
        ui.radio(library.alikes.likeness == likeness, name).on_hover_text(hover).clicked()
    });
    picked.last().map(|likeness| alikes::Msg::Likeness(likeness).into())
}

/// The same choices, for the finder.
pub(super) fn choices() -> impl Iterator<Item = (String, alikes::Msg)> {
    let likeness = Likeness::ALL.into_iter().map(|likeness| {
        let (name, _) = likeness_name(likeness);
        (format!("How alike: {}", name.to_lowercase()), alikes::Msg::Likeness(likeness))
    });
    likeness.chain([(SPARES.to_owned(), alikes::Msg::AskSpares)])
}

#[cfg(test)]
mod tests {
    use sin_core::ContentHash;

    use super::*;
    use crate::app::library::testing::{entry, opened};

    #[test]
    fn each_group_says_what_it_is_and_what_is_to_spare() {
        let file = |name: &str, content: u8| {
            let mut entry = entry(name, "2024:03:01 10:00:00");
            entry.facts.content = ContentHash::from_bytes([content; 32]);
            entry.facts.bytes = 2048;
            entry
        };
        let files = [("a.jpg", 1), ("b.jpg", 1), ("c.jpg", 1), ("d.jpg", 2), ("e.jpg", 2)];
        let mut library = opened(files.map(|(name, content)| file(name, content)).into());
        assert_eq!(runs(&library), None);
        library.collection = Collection::Duplicates;
        library.reselect();
        let said = runs(&library).expect("in groups");
        let said: Vec<(usize, &str)> = said.iter().map(|(n, name)| (*n, name.as_ref())).collect();
        let three = "Identical files \u{b7} 3 photos \u{b7} 2 spare, 4.0 KB";
        let two = "Identical files \u{b7} 2 photos \u{b7} 1 spare, 2.0 KB";
        assert_eq!(said, [(3, three), (2, two)]);
        library.shown = vec![0];
        let alone = runs(&library).expect("in groups");
        assert!(alone.iter().any(|(count, _)| *count == 1), "{alone:?}");
    }

    #[test]
    fn every_kin_and_likeness_has_its_own_words() {
        let kinds = WORDS.map(|(kin, ..)| kin);
        let words: std::collections::BTreeSet<_> =
            kinds.into_iter().flat_map(|kin| [mark(kin), group_name(kin)]).collect();
        assert_eq!(words.len(), 13, "only Edited is the same in both");
        assert_eq!(choices().count(), 5);
    }
}
