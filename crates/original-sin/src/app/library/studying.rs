//! Finding everything at once: every way the app has of looking at photos,
//! one after another, so one click makes the whole library searchable.

use super::{Cmd, Library, describe, faces, judging, things, tools, writing};
use crate::app::tasks::Kind;

/// The work, in the order it is done: what is quick and needs no download
/// comes first.
pub(crate) const STUDIES: [Kind; 6] =
    [Kind::Judging, Kind::LookAlikes, Kind::Things, Kind::Faces, Kind::Writing, Kind::Learn];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Everything,
}

fn asking(kind: Kind) -> super::Msg {
    match kind {
        Kind::Judging => judging::Msg::Judge.into(),
        Kind::Things => things::Msg::Find.into(),
        Kind::Faces => faces::Msg::Find.into(),
        Kind::Writing => writing::Msg::Read.into(),
        Kind::Learn => describe::Msg::Learn.into(),
        _ => tools::Msg::Run(tools::Tool::LookAlikes).into(),
    }
}

impl Library {
    pub(super) fn study(&mut self, msg: Msg) -> Vec<Cmd> {
        let Msg::Everything = msg;
        self.lined_up = STUDIES.into();
        Vec::new()
    }

    /// Starts the next of the work lined up, once none of it is running.
    pub(super) fn next_study(&mut self) -> Vec<Cmd> {
        if STUDIES.into_iter().any(|kind| self.tasks.is_running(kind)) {
            return Vec::new();
        }
        let next = self.lined_up.pop_front();
        next.map(|kind| self.on(asking(kind))).unwrap_or_default()
    }

    /// Stopping one of the work lined up stops the rest too.
    pub(crate) fn forget_studies(&mut self, stopped: Kind) {
        if STUDIES.contains(&stopped) {
            self.lined_up.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::library;

    fn running(library: &Library) -> Vec<Kind> {
        library.tasks.running().iter().map(|task| task.kind).collect()
    }

    #[test]
    fn everything_is_found_one_after_another_until_stopped() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        assert_eq!(library.on(Msg::Everything.into()).len(), 1);
        assert_eq!(running(&library), [Kind::Judging]);
        assert_eq!(library.lined_up.len(), 5);
        library.tasks.finish(Kind::Judging);
        assert_eq!(library.next_study().len(), 1);
        assert_eq!(running(&library), [Kind::LookAlikes]);
        library.forget_studies(Kind::Export);
        assert_eq!(library.lined_up.len(), 4, "an export has nothing to do with it");
        library.forget_studies(Kind::LookAlikes);
        library.tasks.finish(Kind::LookAlikes);
        assert!(library.next_study().is_empty() && running(&library).is_empty());
    }

    #[test]
    fn every_kind_of_work_lined_up_starts_that_kind() {
        for kind in STUDIES {
            let mut library = library(&["a.jpg"]);
            drop(library.on(asking(kind)));
            assert_eq!(running(&library), [kind]);
        }
    }
}
