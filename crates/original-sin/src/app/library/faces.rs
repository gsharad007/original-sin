//! Faces: found in the background, gathered by who they look like, and named
//! here. Naming writes face regions into the photos' sidecars, like typing a
//! name with a face picked in the viewer.

use std::path::PathBuf;

use sin_catalog::{Area, Collection, Edit, Entry, Face};
use sin_core::ContentHash;
use sin_library::faces::{Candidate, Faces as Index, Group, Spotted, same_face};

use super::history::{Guess, Step};
use super::{Cmd, Library, plural};
use crate::app::tasks::Kind;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faces {
    /// What searching the photos has found so far.
    pub index: Index,
    /// Unnamed faces gathered by look, largest group first.
    pub groups: Vec<Group>,
    /// The group whose photos are on show, to be named.
    pub chosen: Option<usize>,
    /// Whether the viewer draws boxes round faces.
    pub boxes: bool,
    /// A face picked in the viewer: the next name typed is theirs.
    pub picked: Option<Area>,
    /// The name being typed for the group on show.
    pub draft: String,
}

impl Faces {
    /// The group on show, if any.
    #[must_use]
    pub fn chosen_group(&self) -> Option<&Group> {
        self.chosen.and_then(|at| self.groups.get(at))
    }
}

/// Photos to search for faces, skipping what earlier searches found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunt {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
    pub known: Index,
}

/// What the search found, and anything to tell the user about it.
#[derive(Debug, PartialEq, Eq)]
pub struct Search {
    pub index: Index,
    pub note: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    Find,
    Found(Result<Search, String>),
    Grouped(Vec<Group>),
    Choose(usize),
    Draft(String),
    /// Names every face in the group on show.
    Name(String),
    Boxes(bool),
    Pick(Option<Area>),
    /// Takes the chosen photos' faces out of the group on show.
    NotThem,
}

impl Library {
    pub(super) fn faces(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Find => self.find_faces(),
            Msg::Found(found) if self.tasks.is_running(Kind::Faces) => self.found_faces(found),
            // WHY: a search abandoned when another library opened
            Msg::Found(_) => Vec::new(),
            Msg::Name(name) => self.name_group(&name),
            Msg::NotThem => self.not_them(),
            other => self.no_command(|library| library.set_faces(other)),
        }
    }

    /// The groups found, the group chosen, the name typed, the boxes shown
    /// and the face picked.
    fn set_faces(&mut self, msg: Msg) {
        match msg {
            Msg::Grouped(groups) => {
                self.faces.groups = groups;
                self.faces.chosen = None;
            }
            Msg::Choose(at) => self.choose_group(at),
            Msg::Draft(text) => self.faces.draft = text,
            Msg::Boxes(on) => self.faces.boxes = on,
            Msg::Pick(area) => self.faces.picked = area,
            _ => {}
        }
    }

    fn find_faces(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = self.catalog.files();
        let photos: Vec<_> = entries.map(|e| (e.path().to_path_buf(), e.facts.content)).collect();
        if photos.is_empty() {
            return Vec::new();
        }
        let known = self.faces.index.clone();
        self.start(Kind::Faces, photos.len(), Cmd::FindFaces(Hunt { root, photos, known }))
    }

    fn found_faces(&mut self, found: Result<Search, String>) -> Vec<Cmd> {
        self.tasks.finish(Kind::Faces);
        match found {
            Ok(search) => self.take_faces(search),
            Err(error) => {
                self.notice = Some(error);
                Vec::new()
            }
        }
    }

    /// Keeps the faces found, which also makes their photos people, and
    /// gathers them again.
    fn take_faces(&mut self, Search { index, note }: Search) -> Vec<Cmd> {
        let with = self.catalog.files().filter(|entry| {
            index.get(entry.facts.content).is_some_and(|found| !found.faces.is_empty())
        });
        let (videos, photos): (Vec<_>, Vec<_>) = with.partition(|entry| entry.is_video());
        let kept = self.faces.index.take(index);
        let found = match videos.len() {
            0 => format!("Faces found in {}.", plural(photos.len(), "photo", "photos")),
            videos => format!(
                "Faces found in {} and {}.",
                plural(photos.len(), "photo", "photos"),
                plural(videos, "video", "videos")
            ),
        };
        self.notice = Some(note.map_or_else(|| found.clone(), |note| format!("{found} {note}")));
        self.see_things();
        let mut commands = self.regroup();
        commands.extend(kept.then(|| Cmd::SaveFaces(self.faces.index.clone())));
        commands
    }

    /// Asks for the unnamed faces to be gathered again.
    pub(crate) fn regroup(&mut self) -> Vec<Cmd> {
        let candidates = self.candidates();
        if candidates.is_empty() {
            self.faces.groups.clear();
            self.faces.chosen = None;
            return Vec::new();
        }
        vec![Cmd::GroupFaces(candidates)]
    }

    /// Every face with a signature, named where a sidecar names it; a
    /// virtual copy's faces are its photo's.
    fn candidates(&self) -> Vec<Candidate> {
        self.catalog
            .files()
            .filter_map(|entry| Some((entry, self.faces.index.get(entry.facts.content)?)))
            .flat_map(|(entry, searched)| {
                searched.faces.iter().filter_map(move |spotted| candidate(entry, spotted))
            })
            .collect()
    }

    /// The faces to outline on a photo: those found by searching, named
    /// where a sidecar names them, then named faces the search missed.
    pub fn faces_on(&self, at: usize) -> Vec<(Area, Option<&str>)> {
        let Some(entry) = self.catalog.get(at) else { return Vec::new() };
        let named: Vec<(Area, &str)> = entry
            .meta
            .people
            .iter()
            .filter_map(|face| Some((face.area?, face.name.as_str())))
            .collect();
        let name_of = |area: Area| named.iter().find(|(at, _)| same_face(*at, area));
        let spotted = self.faces.index.get(entry.facts.content).map(|found| found.faces.as_slice());
        let mut shown: Vec<(Area, Option<&str>)> = spotted
            .unwrap_or_default()
            .iter()
            .map(|spotted| (spotted.area, name_of(spotted.area).map(|&(_, name)| name)))
            .collect();
        for &(area, name) in &named {
            if !shown.iter().any(|&(at, _)| same_face(at, area)) {
                shown.push((area, Some(name)));
            }
        }
        shown
    }

    fn choose_group(&mut self, at: usize) {
        let Some(group) = self.faces.groups.get(at) else { return };
        let mut paths: Vec<_> = group.faces.iter().map(|(path, _)| path.clone()).collect();
        paths.dedup();
        self.faces.chosen = Some(at);
        self.collection = Collection::Paths(paths);
        self.reselect();
    }

    /// Takes the chosen photos' faces out of the group on show, for good:
    /// they are left out of every group, and can still be named in the
    /// viewer. A group left empty goes.
    fn not_them(&mut self) -> Vec<Cmd> {
        let Some(chosen) = self.faces.chosen else { return Vec::new() };
        let out = self.chosen_in_group(chosen);
        let before = self.set_apart(&out);
        if let Some(group) = self.faces.groups.get_mut(chosen) {
            group.faces.retain(|face| !out.contains(face));
        }
        if self.faces.groups.get(chosen).is_some_and(|group| group.faces.is_empty()) {
            self.faces.groups.remove(chosen);
            self.faces.chosen = None;
            self.collection = Collection::All;
        } else {
            self.choose_group(chosen);
        }
        self.remember(Step::guesses(before))
    }

    /// Marks each face as apart from every group, returning how each was
    /// before.
    fn set_apart(&mut self, faces: &[(PathBuf, Area)]) -> Vec<Guess> {
        let mut before = Vec::new();
        for (path, area) in faces {
            let Some(entry) = self.catalog.find(path).and_then(|at| self.catalog.get(at)) else {
                continue;
            };
            let content = entry.facts.content;
            let was = self.faces.index.set_apart(content, *area, true);
            before.extend(was.map(|was| Guess::Apart(content, *area, was)));
        }
        before
    }

    /// The faces of a group on the chosen photos.
    pub fn chosen_in_group(&self, group: usize) -> Vec<(PathBuf, Area)> {
        let Some(group) = self.faces.groups.get(group) else { return Vec::new() };
        let targets = self.targets();
        let chosen =
            |path: &PathBuf| self.catalog.find(path).is_some_and(|at| targets.contains(&at));
        group.faces.iter().filter(|(path, _)| chosen(path)).cloned().collect()
    }

    fn name_group(&mut self, name: &str) -> Vec<Cmd> {
        let name = name.trim();
        let Some(group) = self.faces.chosen_group().cloned() else { return Vec::new() };
        if name.is_empty() {
            return Vec::new();
        }
        let mut before = Vec::new();
        for (path, area) in &group.faces {
            let Some(at) = self.catalog.find(path) else { continue };
            let face = Face { name: name.to_owned(), area: Some(*area) };
            before.extend(self.catalog.apply(&[at], &Edit::AddPerson(face)));
        }
        self.faces.draft.clear();
        self.collection = Collection::Person(name.to_owned());
        self.remember(Step::metas(before))
    }
}

/// The face `spotted` on the photo `entry` as one to group, named where a
/// sidecar names it, if it has a signature.
fn candidate(entry: &Entry, spotted: &Spotted) -> Option<Candidate> {
    let signature = spotted.signature.clone()?;
    let named = entry
        .meta
        .people
        .iter()
        .find(|face| face.area.is_some_and(|area| same_face(area, spotted.area)));
    Some(Candidate {
        photo: entry.path().to_path_buf(),
        area: spotted.area,
        signature,
        name: named.map(|face| face.name.clone()),
        apart: spotted.apart,
    })
}

#[cfg(test)]
mod tests {
    use sin_catalog::Catalog;
    use sin_faces::Signature;
    use sin_library::faces::Searched;

    use super::*;
    use crate::app::library::testing::entry;

    const AREA: Area = Area { x: 5000, y: 4000, w: 2000, h: 2000 };

    fn signature(seed: f32) -> Signature {
        let values: Vec<f32> = (0..128_u8).map(|i| (f32::from(i) + seed).sin()).collect();
        Signature::new(&values).expect("signature")
    }

    /// Two photos with one face each, searched, in an open library.
    fn library() -> Library {
        library_of(["a.jpg", "b.jpg"])
    }

    /// Photos or videos with one face each, searched, in an open library.
    fn library_of(names: [&str; 2]) -> Library {
        let mut library = Library { root: Some("/lib".into()), ..Library::default() };
        let entries =
            vec![entry(names[0], "2024:01:01 10:00:00"), entry(names[1], "2024:01:02 10:00:00")];
        let found: Vec<_> = entries
            .iter()
            .map(|e| {
                let spotted = Spotted { area: AREA, signature: Some(signature(1.0)), apart: false };
                (e.facts.content, Searched { recognised: true, faces: vec![spotted] })
            })
            .collect();
        library.adopt(Catalog::new(entries, sin_catalog::Albums::default()), None);
        library.faces.index.extend(found);
        library
    }

    fn group() -> Group {
        Group { faces: vec![("a.jpg".into(), AREA), ("b.jpg".into(), AREA)], guess: None }
    }

    #[test]
    fn finding_sends_every_photo_with_what_is_known() {
        let mut library = library();
        let commands = library.faces(Msg::Find);
        let [Cmd::FindFaces(Hunt { photos, known, .. })] = &commands[..] else {
            panic!("{commands:?}")
        };
        assert_eq!(photos.len(), 2);
        assert_eq!(known.len(), 2);
        assert!(library.tasks.is_running(Kind::Faces));
        assert!(library.faces(Msg::Find).is_empty(), "not while a search runs");
    }

    #[test]
    fn videos_are_searched_and_counted_apart_from_photos() {
        let mut library = library_of(["a.jpg", "clip.mp4"]);
        let index = std::mem::take(&mut library.faces.index);
        let commands = library.faces(Msg::Find);
        let [Cmd::FindFaces(Hunt { photos, .. })] = &commands[..] else { panic!("{commands:?}") };
        assert!(photos.iter().any(|(path, _)| path.ends_with("clip.mp4")), "{photos:?}");
        drop(library.faces(Msg::Found(Ok(Search { index, note: None }))));
        assert_eq!(library.notice.as_deref(), Some("Faces found in 1 photo and 1 video."));
    }

    #[test]
    fn found_faces_are_kept_counted_and_grouped() {
        let mut library = library();
        let index = std::mem::take(&mut library.faces.index);
        let search = || Search { index: index.clone(), note: Some("No model.".into()) };
        assert!(library.faces(Msg::Found(Ok(search()))).is_empty(), "no search was under way");
        assert_eq!(library.overview.things, [], "no faces, no people");
        library.tasks.start(Kind::Faces, 0);
        let commands = library.faces(Msg::Found(Ok(search())));
        let [Cmd::GroupFaces(candidates)] = &commands[..] else { panic!("{commands:?}") };
        assert_eq!(candidates.len(), 2);
        assert!(candidates.iter().all(|c| c.name.is_none()));
        assert_eq!(library.notice.as_deref(), Some("Faces found in 2 photos. No model."));
        assert_eq!(library.overview.things, [("people".to_owned(), 2)], "found faces are people");
        library.tasks.start(Kind::Faces, 0);
        assert_eq!(library.faces(Msg::Found(Err("Stopped.".into()))), Vec::<Cmd>::new());
        assert_eq!(library.notice.as_deref(), Some("Stopped."));
    }

    #[test]
    fn naming_a_group_names_each_face_and_undoes_in_one_step() {
        let mut library = library();
        drop(library.faces(Msg::Grouped(vec![group()])));
        drop(library.faces(Msg::Choose(0)));
        assert_eq!(library.shown.len(), 2);
        assert_eq!(library.faces.chosen, Some(0));
        let commands = library.faces(Msg::Name(" Ada ".into()));
        assert!(commands.iter().any(|c| matches!(c, Cmd::Write { items, .. } if items.len() == 2)));
        let all_named =
            |found: &[Candidate]| found.iter().all(|f| f.name.as_deref() == Some("Ada"));
        assert!(commands.iter().any(|c| matches!(c, Cmd::GroupFaces(found) if all_named(found))));
        assert_eq!(library.collection, Collection::Person("Ada".into()));
        let named = library.catalog.entries().iter().filter(|e| e.meta.has_person("Ada")).count();
        assert_eq!(named, 2);
        drop(library.edit(super::super::edit::Msg::Undo));
        assert!(library.catalog.entries().iter().all(|e| e.meta.people.is_empty()));
    }

    #[test]
    fn boxes_picks_and_bad_choices_change_nothing_else() {
        let mut library = library();
        drop(library.faces(Msg::Boxes(true)));
        drop(library.faces(Msg::Pick(Some(AREA))));
        assert!(library.faces.boxes && library.faces.picked == Some(AREA));
        drop(library.faces(Msg::Choose(3)));
        assert_eq!(library.faces.chosen, None);
        assert!(library.faces(Msg::Name("Ada".into())).is_empty(), "no group on show");
        drop(library.faces(Msg::Grouped(vec![group()])));
        drop(library.faces(Msg::Choose(0)));
        assert_eq!(library.faces(Msg::Name("  ".into())), Vec::<Cmd>::new());
        library.faces.index = Index::default();
        assert!(library.regroup().is_empty() && library.faces.groups.is_empty());
    }

    #[test]
    fn the_typed_name_is_kept_until_used_and_other_views_end_the_choice() {
        let mut library = library();
        drop(library.faces(Msg::Grouped(vec![group()])));
        drop(library.faces(Msg::Choose(0)));
        drop(library.faces(Msg::Draft("Ad".into())));
        assert_eq!(library.faces.draft, "Ad");
        drop(library.faces(Msg::Name("Ada".into())));
        assert_eq!(library.faces.draft, "");
        drop(library.faces(Msg::Choose(0)));
        library.browse(super::super::browse::Msg::Show(Collection::All));
        assert_eq!(library.faces.chosen, None);
    }

    #[test]
    fn photos_outline_found_and_named_faces_once_each() {
        let mut library = library();
        assert_eq!(library.faces_on(0), [(AREA, None)]);
        let elsewhere = Area { x: 2000, y: 2000, w: 1000, h: 1000 };
        let near = Area { x: 5100, ..AREA };
        let named = [("Ada", near), ("Bo", elsewhere)];
        let people = named.map(|(name, area)| Face { name: name.into(), area: Some(area) });
        let unplaced = Face { name: "Cy".into(), area: None };
        for face in people.into_iter().chain([unplaced]) {
            drop(library.catalog.apply(&[0], &Edit::AddPerson(face)));
        }
        assert_eq!(library.faces_on(0), [(AREA, Some("Ada")), (elsewhere, Some("Bo"))]);
        assert_eq!(library.faces_on(9), Vec::<(Area, Option<&str>)>::new());
    }

    /// The library with its one group on show and `b.jpg` chosen.
    fn showing_the_group() -> Library {
        let mut library = library();
        drop(library.faces(Msg::Grouped(vec![group()])));
        drop(library.faces(Msg::Choose(0)));
        let b = library.catalog.find(std::path::Path::new("b.jpg")).expect("b");
        library.selected = [b].into();
        library
    }

    fn apart(library: &Library, name: &str) -> bool {
        library.candidates().iter().any(|c| c.apart && c.photo.ends_with(name))
    }

    #[test]
    fn a_wrong_face_leaves_the_group_for_good_until_undone() {
        let mut library = showing_the_group();
        let commands = library.faces(Msg::NotThem);
        assert!(matches!(&commands[..], [Cmd::SaveFaces(_)]), "{commands:?}");
        assert_eq!((library.faces.groups[0].faces.len(), library.shown.len()), (1, 1));
        assert!(apart(&library, "b.jpg") && !apart(&library, "a.jpg"));
        let commands = library.undo();
        let regrouped = |found: &[Candidate]| found.iter().all(|face| !face.apart);
        assert!(commands.iter().any(|c| matches!(c, Cmd::GroupFaces(found) if regrouped(found))));
        assert!(commands.iter().any(|c| matches!(c, Cmd::SaveFaces(_))));
    }

    #[test]
    fn taking_every_face_out_closes_the_group() {
        let mut library = library();
        assert!(library.faces(Msg::NotThem).is_empty(), "no group on show");
        let mut library = showing_the_group();
        library.selected = library.shown.iter().copied().collect();
        drop(library.faces(Msg::NotThem));
        assert!(library.faces.groups.is_empty() && library.faces.chosen.is_none());
        assert_eq!(library.collection, Collection::All);
    }

    #[test]
    fn faces_taken_out_during_a_search_stay_out() {
        let mut library = showing_the_group();
        let index = library.faces.index.clone();
        drop(library.faces(Msg::NotThem));
        library.tasks.start(Kind::Faces, 0);
        let commands = library.faces(Msg::Found(Ok(Search { index, note: None })));
        assert!(commands.iter().any(|c| matches!(c, Cmd::SaveFaces(_))), "{commands:?}");
        assert!(apart(&library, "b.jpg"));
    }
}
