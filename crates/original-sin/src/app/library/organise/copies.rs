//! Virtual copies: more than one set of edits for one file, each kept in a
//! sidecar of its own beside the photo.

use std::path::PathBuf;

use sin_catalog::Entry;
use sin_library::organise::Job;

use super::{Ask, Asked, Cmd, Library};

const FORGET: &str =
    "Only the copies' own edits and details go, to the system's trash. The photo stays.";

impl Library {
    /// Makes a virtual copy of each chosen photo, with its edits as they
    /// are, and shows the copies: in the viewer, the first of them.
    pub(super) fn make_copies(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone().filter(|_| self.ready()) else { return Vec::new() };
        let chosen = self.in_order();
        let made: Vec<usize> =
            chosen.into_iter().filter_map(|at| self.catalog.add_copy(at)).collect();
        if made.is_empty() {
            return Vec::new();
        }
        let items: Vec<_> = made
            .iter()
            .filter_map(|&at| self.catalog.get(at))
            .map(|entry| (entry.path().to_path_buf(), entry.copy, entry.meta.clone()))
            .collect();
        self.saving(&items);
        self.show_copies(&made);
        vec![Cmd::Write { root, items }]
    }

    /// Says what was made and chooses it: in the viewer, the first copy.
    fn show_copies(&mut self, made: &[usize]) {
        let Some(&first) = made.first() else { return };
        self.notice = Some(match made {
            [one] => format!("Made {}, with edits of its own.", self.named(*one)),
            _ => format!("Made {} virtual copies, each with edits of its own.", made.len()),
        });
        let copies: Vec<Entry> =
            made.iter().filter_map(|&at| self.catalog.get(at)).cloned().collect();
        self.catalog.count_change(&mut self.overview, (&[], &copies));
        self.reselect();
        self.selected = made.iter().copied().collect();
        self.anchor = Some(first);
        if self.viewer.is_some() {
            self.jump(Some(first));
        } else {
            self.focus = Some(first);
            self.sync_drafts();
        }
    }

    /// Asks to remove the chosen virtual copies, which only bins their
    /// sidecars.
    pub(super) fn ask_forget(&mut self, copies: &[usize]) {
        if copies.is_empty() {
            return;
        }
        let mut by_photo: Vec<(PathBuf, Vec<u16>)> = Vec::new();
        for entry in copies.iter().filter_map(|&at| self.catalog.get(at)) {
            match by_photo.iter_mut().find(|(path, _)| path == entry.path()) {
                Some((_, numbers)) => numbers.push(entry.copy),
                None => by_photo.push((entry.path().to_path_buf(), vec![entry.copy])),
            }
        }
        let what = match copies {
            [one] => self.named(*one),
            many => format!("{} virtual copies", many.len()),
        };
        let question = format!("Remove {what}?");
        let job = Job::Forget(by_photo);
        self.organising.ask =
            Some(Ask { job: Asked::Files(job), question, detail: FORGET, action: "Remove" });
    }

    /// Takes removed virtual copies out, keeping the focus and viewer on
    /// what stays.
    pub(super) fn forget_copies(
        &mut self,
        copies: &[(PathBuf, Vec<u16>)],
    ) -> Vec<(Entry, Vec<String>)> {
        let numbered = copies
            .iter()
            .flat_map(|(path, numbers)| numbers.iter().map(move |&copy| (path.clone(), copy)));
        let going: Vec<(PathBuf, u16)> = numbered.collect();
        let next = self.next_staying(|entry| {
            going.iter().any(|(path, copy)| *copy == entry.copy && path == entry.path())
        });
        let removed = self.catalog.remove_copies(&going);
        self.went(next, removed)
    }

    /// Whether every chosen photo is a virtual copy, so binning them
    /// removes only the copies.
    pub fn only_copies(&self) -> bool {
        let targets = self.targets();
        let copy = |at: &usize| self.catalog.get(*at).is_some_and(Entry::is_copy);
        !targets.is_empty() && targets.iter().all(copy)
    }

    fn named(&self, at: usize) -> String {
        self.catalog.get(at).map(Entry::name).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sin_catalog::Edit;

    use super::super::Msg;
    use super::*;
    use crate::app::library::testing::library;
    use crate::app::library::{Msg as LibraryMsg, Viewer, edit, tools};

    fn viewing_a_copy() -> (Library, usize) {
        let mut library = library(&["a.jpg", "b.jpg"]);
        let a = library.catalog.find(Path::new("a.jpg")).expect("a");
        library.viewer = Some(Viewer::new(a));
        drop(library.on(LibraryMsg::Edit(edit::Msg::Apply(Edit::Favorite(true)))));
        drop(library.organise(Msg::VirtualCopy));
        let copy = library.viewer.as_ref().map(|viewer| viewer.at).expect("viewing");
        (library, copy)
    }

    fn viewed(library: &Library) -> Option<String> {
        library.viewer.as_ref().and_then(|v| library.catalog.get(v.at)).map(Entry::name)
    }

    #[test]
    fn a_virtual_copy_is_made_shown_and_saved_with_its_number() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.viewer = Some(Viewer::new(0));
        let commands = library.organise(Msg::VirtualCopy);
        let copy = library.viewer.as_ref().map(|viewer| viewer.at).expect("viewing");
        let entry = library.catalog.get(copy).expect("made").clone();
        assert_eq!(entry.name(), "a.jpg (copy 1)");
        let items = vec![("a.jpg".into(), 1, entry.meta)];
        assert_eq!(commands, [Cmd::Write { root: "/lib".into(), items }]);
        assert_eq!(library.notice.as_deref(), Some("Made a.jpg (copy 1), with edits of its own."));
        assert!(library.shown.contains(&copy) && library.only_copies());
        library.viewer = None;
        library.selected = [0, 1].into();
        drop(library.organise(Msg::VirtualCopy));
        assert_eq!(
            library.notice.as_deref(),
            Some("Made 2 virtual copies, each with edits of its own.")
        );
        assert_eq!((library.catalog.len(), library.selected.len()), (5, 2));
    }

    #[test]
    fn a_copy_keeps_its_own_edits_in_its_own_sidecar() {
        let (mut library, copy) = viewing_a_copy();
        assert!(library.catalog.get(copy).is_some_and(|c| c.meta.favorite), "made as it was");
        let commands = library.on(LibraryMsg::Edit(edit::Msg::Apply(Edit::Favorite(false))));
        let written = |c: &Cmd| matches!(c, Cmd::Write { items, .. } if items[0].1 == 1);
        assert!(commands.iter().any(written), "{commands:?}");
        let photo = library.catalog.find(Path::new("a.jpg")).expect("a");
        assert!(library.catalog.get(photo).is_some_and(|a| a.meta.favorite));
    }

    #[test]
    fn binning_a_copy_removes_only_the_copy() {
        let (mut library, _) = viewing_a_copy();
        drop(library.organise(Msg::Trash));
        let ask = library.organising.ask.clone().expect("asked");
        assert_eq!((ask.question.as_str(), ask.action), ("Remove a.jpg (copy 1)?", "Remove"));
        assert_eq!(ask.job, Asked::Files(Job::Forget(vec![("a.jpg".into(), vec![1])])));
        let commands = library.organise(Msg::Confirm);
        assert!(matches!(&commands[..], [Cmd::Organise { job: Job::Forget(_), .. }, ..]));
        assert_eq!(library.catalog.len(), 2);
        assert!(viewed(&library).is_some_and(|name| !name.contains("copy")));
        drop(library.organise(Msg::Done(vec![("a.jpg".into(), Ok(()))])));
        assert_eq!(library.notice.as_deref(), Some("Removed the virtual copies of 1 photo."));
    }

    #[test]
    fn a_copy_the_trash_refused_comes_back() {
        let (mut library, _) = viewing_a_copy();
        drop(library.organise(Msg::Trash));
        drop(library.organise(Msg::Confirm));
        drop(library.organise(Msg::Done(vec![("a.jpg".into(), Err("full".to_owned()))])));
        assert_eq!(library.catalog.len(), 3);
        assert!(library.catalog.entries().iter().any(|e| e.name() == "a.jpg (copy 1)"));
    }

    #[test]
    fn moving_or_renaming_a_copy_moves_its_file_once() {
        let (mut library, copy) = viewing_a_copy();
        library.viewer = None;
        let photo = library.catalog.find(Path::new("a.jpg")).expect("a");
        library.selected = [photo, copy].into();
        assert!(!library.only_copies());
        drop(library.organise(Msg::Rename));
        assert_eq!(library.organising.renaming.take().map(|r| r.photos), Some(vec![photo]));
        let picked = tools::Msg::Picked(tools::Purpose::MoveTo, "/lib/trips".into());
        drop(library.on(LibraryMsg::Tool(picked)));
        let ask = library.organising.ask.clone().expect("asked");
        let moved = vec![("a.jpg".into(), "trips/a.jpg".into())];
        assert_eq!(
            (ask.question.as_str(), ask.job),
            ("Move a.jpg to trips?", Asked::Files(Job::Relocate(moved)))
        );
        drop(library.organise(Msg::Confirm));
        assert_eq!(
            library.catalog.get(copy).map(|c| c.path().to_path_buf()),
            Some("trips/a.jpg".into())
        );
    }
}
