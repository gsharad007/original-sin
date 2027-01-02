//! What the user says about photos.
//!
//! Ratings, flags, labels, tags, people, captions, places, rotation and
//! albums. Each change is written to the
//! photo's XMP sidecar in the background; the original file is never touched.

use std::path::PathBuf;

use sin_catalog::{Edit, Face, Tag, when};

use super::history::{Last, Step};
use super::{Cmd, Library};
use crate::app::tasks::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Tag,
    Person,
    Album,
    Caption,
    /// What is remarked of the photo, which copies do not carry.
    Note,
    SearchName,
    Latitude,
    Longitude,
    Clock,
    Template,
    Side,
    Shift,
    Taken,
    Watermark,
    ShareTitle,
    Creator,
    Copyright,
    /// The caption a template gives, which each photo fills in.
    Wording,
    /// The keywords a template gives.
    Keywords,
    /// The name to save the creator, copyright, caption and keywords under.
    RightsName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Apply(Edit),
    Draft(Field, String),
    Commit(Field),
    LeaveAlbum(String),
    DeleteAlbum(String),
    ForgetSearch(String),
    Saved(Result<usize, String>),
    /// What could not be saved before is saved now.
    SavedAfterAll,
    Undo,
    Redo,
    /// Makes the last change again, to the photos chosen now.
    Repeat,
}

/// What a date is typed as.
const WHENS: &str = "a time, a date such as June 1987 or 1980s, or a shift such as +2h or -1d 30m.";

impl Library {
    pub(super) fn edit(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Apply(edit) => self.change(vec![edit]),
            Msg::Draft(field, text) => {
                *self.draft_mut(field) = text;
                Vec::new()
            }
            Msg::Commit(field) => self.commit(field),
            Msg::LeaveAlbum(name) => self.leave_album(&name),
            Msg::DeleteAlbum(name) => self.delete_album(&name),
            Msg::ForgetSearch(name) => self.change_albums(|albums| albums.forget_search(&name)),
            Msg::Undo => self.undo(),
            Msg::Redo => self.redo(),
            Msg::Repeat => self.repeat(),
            saved => self.no_command(|library| library.saved(saved)),
        }
    }

    /// The text typed so far into a field.
    pub fn draft(&self, field: Field) -> &str {
        self.drafts.get(&field).map_or("", String::as_str)
    }

    /// The text typed so far into a field, to change.
    pub(crate) fn draft_mut(&mut self, field: Field) -> &mut String {
        self.drafts.entry(field).or_default()
    }

    fn commit(&mut self, field: Field) -> Vec<Cmd> {
        let text = self.typed_into(field);
        match field {
            Field::Tag | Field::Person | Field::Caption => self.commit_to_photos(field, text),
            Field::Latitude | Field::Longitude => self.place_from_drafts(),
            Field::Shift | Field::Taken => self.fix_dates(field, &text),
            Field::Creator | Field::Copyright => self.commit_rights(field, text),
            Field::Note => self.change(vec![Edit::Note(Some(text))]),
            _ if text.is_empty() => Vec::new(),
            _ => self.commit_name(field, &text),
        }
    }

    /// Tags, a person or a caption put on the photos edited; a person is
    /// only put with a name.
    fn commit_to_photos(&mut self, field: Field, text: String) -> Vec<Cmd> {
        match field {
            Field::Tag => self.edits_then_clear(field, &tag_edits(&text)),
            // WHY: the field commits whenever it is left, also by someone who only read it
            Field::Caption if text == self.own_caption() => Vec::new(),
            Field::Caption => {
                let caption = Some(text).filter(|t| !t.is_empty());
                self.edit(Msg::Apply(Edit::Caption(caption)))
            }
            _ if text.is_empty() => Vec::new(),
            _ => {
                let area = self.faces.picked.take().filter(|_| self.viewer.is_some());
                self.edits_then_clear(field, &[Edit::AddPerson(Face { name: text, area })])
            }
        }
    }

    /// The caption of the photo in focus, which the field shows.
    fn own_caption(&self) -> &str {
        let entry = self.current().and_then(|at| self.catalog.get(at));
        entry.and_then(sin_catalog::Entry::caption).unwrap_or_default().trim()
    }

    /// An album joined, a search saved or creator and copyright saved,
    /// under the name typed.
    fn commit_name(&mut self, field: Field, name: &str) -> Vec<Cmd> {
        match field {
            Field::Album => self.join_album(name),
            Field::SearchName => self.save_search(name),
            Field::RightsName => self.save_template(name),
            _ => Vec::new(),
        }
    }

    /// Moves the chosen photos' times by a typed shift, or sets them to a
    /// typed time, or to a date known only roughly.
    fn fix_dates(&mut self, field: Field, text: &str) -> Vec<Cmd> {
        let targets = self.with_partners(self.targets(), false);
        let before = match field {
            Field::Shift => when::parse_shift(text).map(|s| self.catalog.shift_dates(&targets, s)),
            _ => when::said(text).map(|t| self.catalog.apply(&targets, &Edit::Taken(Some(t)))),
        };
        let Some(before) = before else {
            self.notice = Some(format!("\u{201c}{text}\u{201d} is not {WHENS}"));
            return Vec::new();
        };
        self.draft_mut(field).clear();
        self.remember(Step::metas(before))
    }

    fn edits_then_clear(&mut self, field: Field, edits: &[Edit]) -> Vec<Cmd> {
        self.draft_mut(field).clear();
        self.change(edits.to_vec())
    }

    /// A change the user made, kept to be made again.
    pub(super) fn change(&mut self, edits: Vec<Edit>) -> Vec<Cmd> {
        let commands = self.apply_all(&edits);
        self.history.last = Some(Last::Edits(edits.into_iter().map(on_any_photo).collect()));
        commands
    }

    fn repeat(&mut self) -> Vec<Cmd> {
        match self.history.last.clone() {
            Some(Last::Edits(edits)) => self.apply_all(&edits),
            Some(Last::Album(name)) => self.join_album(&name),
            None => Vec::new(),
        }
    }

    /// Applies the edits to the chosen photos as one step to undo.
    pub(super) fn apply_all(&mut self, edits: &[Edit]) -> Vec<Cmd> {
        let before =
            edits.iter().flat_map(|edit| self.catalog.apply(&self.reach(edit), edit)).collect();
        self.remember(Step::metas(before))
    }

    /// Whether every photo an edit applies to is a favourite.
    pub fn are_favourites(&self) -> bool {
        let is = |at: &usize| self.catalog.get(*at).is_some_and(|photo| photo.meta.favorite);
        if self.viewer.is_some() || self.selected.is_empty() {
            return self.current().as_ref().is_some_and(is);
        }
        self.selected.iter().all(is)
    }

    fn leave_album(&mut self, name: &str) -> Vec<Cmd> {
        let paths = self.target_paths();
        self.change_albums(|albums| albums.remove(name, paths.iter().map(PathBuf::as_path)))
    }

    fn join_album(&mut self, name: &str) -> Vec<Cmd> {
        self.draft_mut(Field::Album).clear();
        self.history.last = Some(Last::Album(name.to_owned()));
        let paths = self.target_paths();
        self.change_albums(|albums| albums.add(name, paths.iter().map(PathBuf::as_path)))
    }

    fn save_search(&mut self, name: &str) -> Vec<Cmd> {
        self.draft_mut(Field::SearchName).clear();
        let query = self.search_text().to_owned();
        self.change_albums(|albums| albums.save_search(name, &query))
    }

    pub(super) fn change_albums<T>(
        &mut self,
        change: impl FnOnce(&mut sin_catalog::Albums) -> T,
    ) -> Vec<Cmd> {
        let before = self.catalog.albums.clone();
        change(&mut self.catalog.albums);
        let shares = self.unshare_since(&before);
        self.remember(Step::albums(before, shares))
    }

    /// Deletes an album, which is then no longer shared either.
    fn delete_album(&mut self, name: &str) -> Vec<Cmd> {
        if self.shares.get(name).is_some() {
            self.notice = Some(super::family::no_longer_kept(name));
        }
        self.change_albums(|albums| albums.delete(name))
    }

    pub(crate) fn target_paths(&self) -> Vec<PathBuf> {
        let chosen = self.with_partners(self.targets(), false);
        let entries = chosen.into_iter().filter_map(|at| self.catalog.get(at));
        entries.map(|entry| entry.path().to_path_buf()).collect()
    }

    /// What the saving of changes tells of how it goes.
    fn saved(&mut self, msg: Msg) {
        match msg {
            Msg::Saved(Ok(count)) => self.tasks.advance(Kind::Save, count),
            Msg::Saved(Err(why)) => {
                self.tasks.finish(Kind::Save);
                self.notice = Some(format!("Could not save: {why}"));
            }
            _ => self.notice = Some("What could not be saved before is saved now.".to_owned()),
        }
    }
}

/// The edit as made to another photo, where a person's face is elsewhere.
fn on_any_photo(edit: Edit) -> Edit {
    match edit {
        Edit::AddPerson(face) => Edit::AddPerson(Face { area: None, ..face }),
        other => other,
    }
}

/// Tags typed as `beach, Places/France`.
pub(super) fn tag_edits(text: &str) -> Vec<Edit> {
    text.split([',', ';']).filter_map(Tag::parse).map(Edit::AddTag).collect()
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Area, Collection, Flag, Rating};

    use super::*;
    use crate::app::library::testing::library;

    fn typed(library: &mut Library, field: Field, text: &str) -> Vec<Cmd> {
        drop(library.edit(Msg::Draft(field, text.into())));
        library.edit(Msg::Commit(field))
    }

    fn written(commands: &[Cmd]) -> usize {
        commands
            .iter()
            .map(|c| if let Cmd::Write { items, .. } = c { items.len() } else { 0 })
            .sum()
    }

    #[test]
    fn rating_the_selection_writes_each_sidecar_once() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.selected = [0, 1].into();
        let commands = library.edit(Msg::Apply(Edit::Rate(Rating::new(4).expect("4"))));
        let saving = library.tasks.get(Kind::Save).map(|task| task.total);
        assert_eq!((written(&commands), saving), (2, Some(2)));
        assert_eq!(
            library.edit(Msg::Apply(Edit::Rate(Rating::new(4).expect("4")))),
            Vec::<Cmd>::new()
        );
        drop(library.edit(Msg::Saved(Ok(2))));
        assert!(!library.tasks.is_running(Kind::Save));
        drop(library.edit(Msg::Saved(Err("a.jpg: full".into()))));
        assert_eq!(library.notice.as_deref(), Some("Could not save: a.jpg: full"));
        drop(library.edit(Msg::SavedAfterAll));
        assert!(library.notice.as_deref().is_some_and(|told| told.ends_with("is saved now.")));
    }

    #[test]
    fn typed_tags_people_and_captions_land_on_the_focus() {
        let mut library = library(&["a.jpg"]);
        assert_eq!(written(&typed(&mut library, Field::Tag, "beach, Places/France")), 1);
        assert_eq!(library.draft(Field::Tag), "");
        drop(typed(&mut library, Field::Person, "Ada"));
        drop(typed(&mut library, Field::Caption, "At the sea"));
        let meta = &library.catalog.entries()[0].meta;
        assert_eq!(meta.tags.len(), 2);
        assert!(meta.has_person("Ada"));
        assert_eq!(meta.caption.as_deref(), Some("At the sea"));
        assert_eq!(typed(&mut library, Field::Person, "  "), Vec::<Cmd>::new());
    }

    #[test]
    fn leaving_the_caption_unchanged_leaves_every_caption() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.selected = [0, 1].into();
        library.focus = Some(0);
        drop(library.catalog.replace_meta(1, sin_catalog::Meta::default()));
        drop(library.catalog.apply(&[1], &Edit::Caption(Some("Dawn".into()))));
        library.sync_drafts();
        assert_eq!(library.edit(Msg::Commit(Field::Caption)), Vec::<Cmd>::new());
        assert_eq!(library.catalog.entries()[1].caption(), Some("Dawn"));
        assert_eq!(written(&typed(&mut library, Field::Caption, "Dusk")), 2, "typed, for both");
        assert_eq!(written(&typed(&mut library, Field::Caption, "")), 2, "cleared, for both");
    }

    #[test]
    fn dates_shift_set_and_go_back_to_the_camera() {
        let mut library = library(&["a.jpg"]);
        let camera = library.catalog.entries()[0].moment();
        assert_eq!(written(&typed(&mut library, Field::Shift, "+1d")), 1);
        assert_eq!(library.catalog.entries()[0].moment(), camera.map(|m| m + 86_400));
        drop(typed(&mut library, Field::Taken, "2020-01-02 03:04"));
        assert_eq!(library.catalog.entries()[0].iso_date().as_deref(), Some("2020-01-02"));
        assert_eq!(typed(&mut library, Field::Shift, "soon"), Vec::<Cmd>::new());
        assert!(library.notice.is_some() && library.draft(Field::Shift) == "soon");
        drop(library.edit(Msg::Apply(Edit::Taken(None))));
        assert_eq!(library.catalog.entries()[0].moment(), camera);
    }

    #[test]
    fn a_person_named_by_their_face_is_repeated_without_its_place() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.view(crate::app::library::viewer::Msg::Open(0));
        let area = Area { x: 1, y: 1, w: 2, h: 2 };
        library.faces.picked = Some(area);
        drop(typed(&mut library, Field::Person, "Ana"));
        library.view(crate::app::library::viewer::Msg::Open(1));
        assert_eq!(written(&library.edit(Msg::Repeat)), 1);
        let people = |at: usize| library.catalog.entries()[at].meta.people.clone();
        assert_eq!(people(0), [Face { name: "Ana".into(), area: Some(area) }]);
        assert_eq!(people(1), [Face { name: "Ana".into(), area: None }]);
        library.view(crate::app::library::viewer::Msg::Open(0));
        assert_eq!(written(&library.edit(Msg::Repeat)), 0, "she is named there already");
    }

    #[test]
    fn albums_and_searches_are_saved_with_the_library() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.selected = [0].into();
        let commands = typed(&mut library, Field::Album, "Trip");
        assert!(
            matches!(&commands[..], [Cmd::SaveAlbums { albums, .. }] if albums.count("Trip") == 1)
        );
        drop(library.edit(Msg::LeaveAlbum("Trip".into())));
        assert_eq!(library.catalog.albums.count("Trip"), 0);
        library.query = "is:fav".into();
        drop(typed(&mut library, Field::SearchName, "Best"));
        assert_eq!(library.catalog.albums.search("Best"), Some("is:fav"));
        drop(library.edit(Msg::ForgetSearch("Best".into())));
        drop(library.edit(Msg::DeleteAlbum("Trip".into())));
        assert_eq!(library.overview.searches.len(), 0);
    }

    #[test]
    fn edits_that_hide_a_photo_move_the_focus_and_save_failures_are_told() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.collection = Collection::All;
        library.query = "-is:reject".into();
        library.reselect();
        let first = library.focus;
        drop(library.edit(Msg::Apply(Edit::Flag(Flag::Rejected))));
        assert_ne!(library.focus, first);
        drop(library.edit(Msg::Saved(Err("disk full".into()))));
        assert!(library.notice.as_deref().is_some_and(|n| n.contains("disk full")));
        assert_eq!(typed(&mut library, Field::Clock, "2"), Vec::<Cmd>::new());
        let fields = [Field::Tag, Field::Person, Field::Album, Field::Caption, Field::SearchName];
        let more = [Field::Latitude, Field::Longitude, Field::Clock, Field::Template, Field::Side];
        for field in fields.into_iter().chain(more) {
            drop(library.edit(Msg::Draft(field, format!("{field:?}"))));
            assert_eq!(library.draft(field), format!("{field:?}"));
        }
    }
}
