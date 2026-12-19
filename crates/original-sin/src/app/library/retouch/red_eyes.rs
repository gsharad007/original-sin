//! Red eyes found for the user: choosing the red-eye brush on a photo
//! with no fixes yet looks for red pupils, and Find red eyes looks again.
//! What is found is fixed in one step, which undo takes back whole; the
//! brush stays in hand for any that were missed.

use std::path::Path;

use sin_catalog::Edit;
use sin_catalog::develop::{Adjust, Spot};

use super::super::history::Step;
use super::super::{Cmd, Library};

impl Library {
    /// Looks for red eyes when the brush is first taken up on a photo
    /// with no red-eye fixes.
    pub(super) fn first_red_eyes(&mut self) -> Vec<Cmd> {
        let fixed = self.current_develop().is_none_or(|recipe| !recipe.red_eye.is_empty());
        if fixed { Vec::new() } else { self.find_red_eyes() }
    }

    /// Asks for the red eyes of the photo shown.
    pub(super) fn find_red_eyes(&mut self) -> Vec<Cmd> {
        let entry = self.current().and_then(|at| self.catalog.get(at));
        let (Some(root), Some(entry)) = (self.root.clone(), entry) else { return Vec::new() };
        if entry.is_video() {
            return Vec::new();
        }
        let (path, turns) = (entry.path().to_path_buf(), entry.meta.rotation.turns());
        self.notice = Some("Looking for red eyes\u{2026}".to_owned());
        vec![Cmd::FindRedEyes { root, path, turns }]
    }

    /// Fixes the red eyes found on the photo still shown, all but those
    /// fixed already, in one step.
    pub(super) fn red_eyes_found(
        &mut self,
        path: &Path,
        found: Result<Vec<Spot>, String>,
    ) -> Vec<Cmd> {
        let shown =
            self.current().filter(|&at| self.catalog.get(at).is_some_and(|e| e.path() == path));
        let (Some(at), Some(recipe)) = (shown, self.current_develop()) else { return Vec::new() };
        let found = match found {
            Ok(found) => found,
            Err(why) => {
                self.notice = Some(why);
                return Vec::new();
            }
        };
        let fresh: Vec<Spot> =
            found.iter().copied().filter(|spot| !covered(*spot, &recipe.red_eye)).collect();
        self.notice = Some(said(found.len(), fresh.len()));
        self.retouch.draft = None;
        let mut before = Vec::new();
        for spot in fresh {
            before.extend(self.catalog.apply(&[at], &Edit::Develop(Adjust::AddRedEye(spot))));
        }
        self.remember(Step::metas(before))
    }
}

/// Whether a fix already covers the middle of `spot`.
fn covered(spot: Spot, fixed: &[Spot]) -> bool {
    let [x, y, _] = spot.parts();
    fixed.iter().any(|fix| {
        let [fx, fy, radius] = fix.parts();
        (x - fx).hypot(y - fy) <= radius
    })
}

fn said(found: usize, fresh: usize) -> String {
    let eyes = |count: usize| if count == 1 { "eye" } else { "eyes" };
    match (found, fresh) {
        (0, _) => {
            "No red eyes were found. Click the centre of each red pupil to fix it.".to_owned()
        }
        (_, 0) => "The red eyes found are fixed already.".to_owned(),
        (_, fresh) => format!("Fixed {fresh} red {}. Click any others.", eyes(fresh)),
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::develop::Develop;

    use super::super::{Brush, Msg};
    use super::*;
    use crate::app::library::testing::library;

    fn spot(x: f64) -> Spot {
        Spot::new(x, 0.4, 0.01).expect("spot")
    }

    fn fixes(library: &Library) -> Vec<Spot> {
        library.catalog.entries()[0].meta.develop.red_eye.clone()
    }

    fn found(path: &str, found: Result<Vec<Spot>, String>) -> Msg {
        Msg::RedEyes { path: path.into(), found }
    }

    #[test]
    fn taking_up_the_brush_looks_for_red_eyes_once_and_the_button_again() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.focus = Some(0);
        let commands = library.retouch(Msg::Brush(Some(Brush::RedEye)));
        let [Cmd::FindRedEyes { path, turns, .. }] = &commands[..] else { panic!("{commands:?}") };
        assert_eq!((path.to_str(), *turns), (Some("a.jpg"), 0));
        assert_eq!(library.notice.as_deref(), Some("Looking for red eyes\u{2026}"));
        drop(library.retouch(found("a.jpg", Ok(vec![spot(0.3)]))));
        assert_eq!(library.retouch(Msg::Brush(Some(Brush::RedEye))), [], "fixed already");
        assert!(matches!(&library.retouch(Msg::FindRedEyes)[..], [Cmd::FindRedEyes { .. }]));
        assert_eq!(library.retouch(Msg::Brush(Some(Brush::Heal))), []);
        library.focus = None;
        assert_eq!(library.retouch(Msg::FindRedEyes), [], "no photo shown");
    }

    #[test]
    fn red_eyes_found_are_fixed_in_one_step_but_not_twice() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.focus = Some(0);
        drop(library.retouch(found("a.jpg", Ok(vec![spot(0.3), spot(0.6)]))));
        assert_eq!(fixes(&library), [spot(0.3), spot(0.6)]);
        assert_eq!(library.notice.as_deref(), Some("Fixed 2 red eyes. Click any others."));
        drop(library.retouch(found("a.jpg", Ok(vec![spot(0.6), spot(0.8)]))));
        assert_eq!(fixes(&library), [spot(0.3), spot(0.6), spot(0.8)]);
        assert_eq!(library.notice.as_deref(), Some("Fixed 1 red eye. Click any others."));
        drop(library.retouch(found("a.jpg", Ok(vec![spot(0.8)]))));
        assert_eq!(library.notice.as_deref(), Some("The red eyes found are fixed already."));
        drop(library.undo());
        assert_eq!(fixes(&library), [spot(0.3), spot(0.6)], "the last finding goes back whole");
        drop(library.undo());
        assert_eq!(library.catalog.entries()[0].meta.develop, Develop::default());
    }

    #[test]
    fn nothing_found_failures_and_late_answers_are_told_or_left() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.focus = Some(0);
        drop(library.retouch(found("a.jpg", Ok(vec![]))));
        assert!(library.notice.as_deref().is_some_and(|said| said.starts_with("No red eyes")));
        drop(library.retouch(found("a.jpg", Err("The photo could not be read.".into()))));
        assert_eq!(library.notice.as_deref(), Some("The photo could not be read."));
        drop(library.retouch(found("b.jpg", Ok(vec![spot(0.3)]))));
        assert!(fixes(&library).is_empty(), "another photo is shown now");
        assert_eq!(library.catalog.entries()[1].meta.develop.red_eye, []);
    }
}
