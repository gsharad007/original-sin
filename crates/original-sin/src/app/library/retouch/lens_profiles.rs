//! Lens profiles for the chosen photos: each is looked up in lensfun's
//! database for its own lens, focal length and aperture on a worker, and
//! all found are set in one step that undo takes back whole.
//!
//! A profile is worked out for one photo, as a crop is drawn on one, so
//! pasted edits and presets leave each photo's own profile as it was.

use std::path::PathBuf;

use sin_catalog::Edit;
use sin_catalog::develop::{Adjust, Optic};
use sin_catalog::lenses::Found;

use super::super::history::Step;
use super::super::{Cmd, Library};

/// A photo by its path and, for a virtual copy, its number.
pub(crate) type Photo = (PathBuf, u16);

impl Library {
    /// Asks for the profiles of the chosen photos' lenses.
    pub(super) fn find_lens_profiles(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let chosen = self.targets().into_iter().filter_map(|at| self.catalog.get(at));
        let photos: Vec<Photo> = chosen
            .filter(|entry| !entry.is_video())
            .map(|entry| (entry.path().to_path_buf(), entry.copy))
            .collect();
        if photos.is_empty() {
            return Vec::new();
        }
        self.notice = Some("Looking for lens profiles\u{2026}".to_owned());
        vec![Cmd::FindLensProfiles { root, photos }]
    }

    /// Sets the profiles found, each on its own photo, in one step.
    pub(super) fn lens_profiles_found(
        &mut self,
        found: Vec<(Photo, Result<Found, String>)>,
    ) -> Vec<Cmd> {
        self.retouch.draft = None;
        let (mut before, mut corrected, mut missed) = (Vec::new(), Vec::new(), Vec::new());
        for ((path, copy), found) in found {
            let Some(at) = self.catalog.find_copy(&path, copy) else { continue };
            match found {
                Ok(Found { lens, profile }) => {
                    let set = Adjust::Optic(Optic::Profile(Some(Box::new(profile))));
                    before.extend(self.catalog.apply(&[at], &Edit::Develop(set)));
                    corrected.push(lens);
                }
                Err(why) => missed.push(why),
            }
        }
        self.notice = Some(said(&corrected, &missed));
        self.remember(Step::metas(before))
    }
}

/// What was done: the lens corrected for, or why one photo could not be;
/// otherwise how many were corrected and how many had no profile.
fn said(corrected: &[String], missed: &[String]) -> String {
    let photos = |count: usize| if count == 1 { "photo" } else { "photos" };
    match (corrected, missed) {
        ([lens], []) => format!("Corrected for the {lens}."),
        ([], [first, rest @ ..]) if rest.iter().all(|why| why == first) => first.clone(),
        ([], _) => "No lens profile was found for these photos.".to_owned(),
        (_, []) => format!("Corrected {} photos for their lenses.", corrected.len()),
        (_, _) => format!(
            "Corrected {} {} for their lenses; {} had no profile.",
            corrected.len(),
            photos(corrected.len()),
            missed.len()
        ),
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::develop::{Bend, Profile, Term};

    use super::super::Msg;
    use super::*;
    use crate::app::library::testing::library;

    fn profile(a: f32) -> Profile {
        let term = |v| Term::new(v).expect("finite");
        let bend = Some(Bend::PtLens([term(a), term(0.0), term(0.0)]));
        Profile { bend, fringe: None, shade: None, scale: Term::ONE, aspect: term(1.5) }
    }

    fn found(path: &str, lens: &str, a: f32) -> (Photo, Result<Found, String>) {
        ((path.into(), 0), Ok(Found { lens: lens.to_owned(), profile: profile(a) }))
    }

    fn missed(path: &str, why: &str) -> (Photo, Result<Found, String>) {
        ((path.into(), 0), Err(why.to_owned()))
    }

    fn profiles(library: &Library) -> Vec<Option<Profile>> {
        let entries = library.catalog.entries().iter();
        entries.map(|e| e.meta.develop.optics.profile.as_deref().copied()).collect()
    }

    #[test]
    fn the_chosen_photos_are_looked_up_together() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
        library.selected.extend([0, 2]);
        let commands = library.retouch(Msg::FindLensProfiles);
        let [Cmd::FindLensProfiles { photos, .. }] = &commands[..] else { panic!("{commands:?}") };
        let names: Vec<_> = photos.iter().map(|(path, copy)| (path.to_str(), *copy)).collect();
        assert_eq!(names, [(Some("a.jpg"), 0), (Some("c.jpg"), 0)]);
        assert_eq!(library.notice.as_deref(), Some("Looking for lens profiles\u{2026}"));
        library.selected.clear();
        library.focus = None;
        assert_eq!(library.retouch(Msg::FindLensProfiles), [], "nothing chosen");
    }

    #[test]
    fn profiles_found_are_set_in_one_step_and_undone_whole() {
        let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
        let found = vec![
            found("a.jpg", "Lens A", 0.01),
            missed("b.jpg", "No profile was found for the Lens B."),
            found("c.jpg", "Lens C", 0.02),
        ];
        drop(library.retouch(Msg::LensProfiles(found)));
        assert_eq!(profiles(&library), [Some(profile(0.01)), None, Some(profile(0.02))]);
        let said = library.notice.as_deref();
        assert_eq!(said, Some("Corrected 2 photos for their lenses; 1 had no profile."));
        drop(library.undo());
        assert_eq!(profiles(&library), [None, None, None]);
    }

    #[test]
    fn what_was_done_is_said_plainly() {
        let none = "No lens profiles are installed.".to_owned();
        assert_eq!(said(&["Lens A".to_owned()], &[]), "Corrected for the Lens A.");
        assert_eq!(said(&[], &[none.clone(), none.clone()]), none);
        assert_eq!(
            said(&[], &[none, "other".to_owned()]),
            "No lens profile was found for these photos."
        );
        assert_eq!(
            said(&["A".to_owned(), "B".to_owned()], &[]),
            "Corrected 2 photos for their lenses."
        );
    }

    #[test]
    fn pasted_edits_and_presets_keep_each_photos_own_profile() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        drop(library.retouch(Msg::LensProfiles(vec![found("a.jpg", "Lens A", 0.01)])));
        library.focus = Some(0);
        drop(library.retouch(Msg::Adjust(Adjust::Exposure(30))));
        drop(library.retouch(Msg::Copy));
        library.focus = Some(1);
        drop(library.retouch(Msg::Paste));
        let pasted = &library.catalog.entries()[1].meta.develop;
        assert_eq!((pasted.exposure, pasted.optics.profile.is_none()), (30, true));
        drop(library.retouch(Msg::LensProfiles(vec![found("b.jpg", "Lens B", 0.02)])));
        library.focus = Some(0);
        drop(library.retouch(Msg::Copy));
        library.focus = Some(1);
        drop(library.retouch(Msg::Paste));
        assert_eq!(profiles(&library), [Some(profile(0.01)), Some(profile(0.02))]);
    }
}
