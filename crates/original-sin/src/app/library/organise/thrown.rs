//! Photos a phone threw away whose files are still in the library: putting
//! them back, and telling those that nothing else holds.

use sin_library::organise::Job;

use super::{Ask, Asked};
use crate::app::library::{Library, plural};

const BACK: &str = "Each gets its earlier name back, in the folder it is in. Nothing already there \
    is replaced.";

impl Library {
    /// Asks to put the chosen photos back among the others.
    pub(super) fn ask_put_back(&mut self) {
        if !self.ready() {
            return;
        }
        let chosen = self.at_hand(self.in_order());
        let moves = self.catalog.put_back(&chosen);
        if moves.is_empty() {
            self.notice = Some("Only photos a phone threw away can be put back.".to_owned());
            return;
        }
        let count = plural(moves.len(), "photo", "photos");
        let question = format!("Put {count} back among your photos?");
        let job = Asked::Files(Job::Relocate(moves));
        self.organising.ask = Some(Ask { job, question, detail: BACK, action: "Put back" });
    }

    /// Chooses the photos on show that no photo in use is.
    pub(super) fn choose_lost(&mut self) {
        let lost = self.catalog.kept_nowhere_else(&self.shown);
        self.notice = Some(chosen(lost.len()));
        self.focus = lost.first().copied().or(self.focus);
        self.anchor = self.focus;
        self.selected = lost.into_iter().collect();
        self.sync_drafts();
    }

    /// How many thrown-away photos of these are kept nowhere else, for the
    /// question before they go for good.
    pub(super) fn lost_with(&self, photos: &[usize]) -> String {
        let is_thrown =
            |at: &usize| self.catalog.get(*at).is_some_and(sin_catalog::Entry::is_trashed);
        let thrown: Vec<usize> = photos.iter().copied().filter(is_thrown).collect();
        match self.catalog.kept_nowhere_else(&thrown).len() {
            0 => String::new(),
            1 => " 1 of them is kept nowhere else in the library.".to_owned(),
            lost => format!(" {lost} of them are kept nowhere else in the library."),
        }
    }
}

fn chosen(lost: usize) -> String {
    match lost {
        0 => "All of these are among your photos too.".to_owned(),
        1 => "Chose the 1 photo kept nowhere else.".to_owned(),
        count => format!("Chose the {count} photos kept nowhere else."),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sin_catalog::Collection;

    use super::*;
    use crate::app::library::testing::{entry, opened};
    use crate::app::library::{Cmd, browse, organise::Msg};

    const KEPT: &str = "2024/.trashed-1700000000-a.jpg";
    const LOST: &str = "2024/.trashed-1700000000-b.jpg";

    /// A photo in use, the same thrown away, and another thrown away, with
    /// those thrown away on show.
    fn thrown() -> Library {
        let when = "2024:03:01 10:00:00";
        let photo = entry("2024/a.jpg", when);
        let mut same = entry(KEPT, when);
        same.facts.content = photo.facts.content;
        let mut library = opened(vec![photo, same, entry(LOST, when)]);
        library.browse(browse::Msg::Show(Collection::Trashed));
        library
    }

    #[test]
    fn those_kept_nowhere_else_are_chosen_and_put_back_once_asked() {
        let mut library = thrown();
        assert_eq!(library.shown.len(), 2);
        drop(library.organise(Msg::ChooseLost));
        let lost = library.catalog.find(Path::new(LOST));
        assert_eq!(library.selected.iter().copied().collect::<Vec<_>>(), Vec::from_iter(lost));
        assert_eq!(library.notice.as_deref(), Some("Chose the 1 photo kept nowhere else."));
        assert_eq!(library.organise(Msg::PutBack), []);
        let question = library.organising.ask.as_ref().map(|ask| ask.question.clone());
        assert_eq!(question.as_deref(), Some("Put 1 photo back among your photos?"));
        let commands = library.organise(Msg::Confirm);
        let moves = vec![(LOST.into(), "2024/b.jpg".into())];
        let wanted = Cmd::Organise { root: "/lib".into(), job: Job::Relocate(moves) };
        assert!(commands.contains(&wanted), "{commands:?}");
        assert_eq!(library.shown.len(), 1, "it is among the others now");
        assert_eq!(library.overview.total, 2);
    }

    #[test]
    fn binning_says_how_many_are_kept_nowhere_else() {
        let mut library = thrown();
        library.selected = library.shown.iter().copied().collect();
        assert_eq!(library.organise(Msg::Trash), []);
        let question = library.organising.ask.take().map(|ask| ask.question);
        let wanted = "Move 2 photos to the trash? 1 of them is kept nowhere else in the library.";
        assert_eq!(question.as_deref(), Some(wanted));
        assert_eq!(library.lost_with(&[]), "");
        let in_use = library.catalog.find(Path::new("2024/a.jpg")).expect("there");
        assert_eq!(library.lost_with(&[in_use]), "", "it was not thrown away");
    }

    #[test]
    fn photos_in_use_cannot_be_put_back() {
        let mut library = thrown();
        library.selected = library.catalog.find(Path::new("2024/a.jpg")).into_iter().collect();
        assert_eq!(library.organise(Msg::PutBack), []);
        assert!(library.organising.ask.is_none() && library.notice.is_some());
        library.shown.clear();
        drop(library.organise(Msg::ChooseLost));
        assert_eq!(library.notice.as_deref(), Some("All of these are among your photos too."));
        assert!(library.selected.is_empty());
    }
}
