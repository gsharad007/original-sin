//! Faces: found in the background, gathered by who they look like, and named
//! here. Naming writes face regions into the photos' sidecars, like typing a
//! name with a face picked in the viewer.

use std::path::PathBuf;

use rayon::prelude::*;
use sin_catalog::{Area, Collection, Edit, Entry, Face, Held, Meta};
use sin_core::{ContentHash, Facts};
use sin_sight::faces::{Candidate, Faces as Index, Group, Spotted, same_face};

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
    /// How many times groups were asked for: only the last answer counts.
    pub asked: u64,
}

impl Faces {
    /// The group on show, if any.
    #[must_use]
    pub fn chosen_group(&self) -> Option<&Group> {
        self.chosen.and_then(|at| self.groups.get(at))
    }

    /// For another library: nothing, and no answer still to come wanted.
    pub(super) fn kept(&self) -> Self {
        Self { asked: self.asked + 1, ..Self::default() }
    }

    /// Takes the groups asked for last. The group on show stays so while it
    /// is the same faces, so that a name being typed keeps its field.
    fn regrouped(&mut self, asked: u64, groups: Vec<Group>) {
        if asked != self.asked {
            return;
        }
        let shown = self.chosen_group().map(|group| &group.faces);
        self.chosen = shown.and_then(|shown| groups.iter().position(|g| g.faces == *shown));
        self.groups = groups;
    }
}

/// Photos to search for faces, skipping what earlier searches found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunt {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
    pub known: Index,
}

/// Faces to be gathered by who they look like.
#[derive(Clone, Debug, PartialEq)]
pub struct Gathering {
    /// Which asking this is, given back with the groups.
    pub asked: u64,
    /// The photos they are on, and what is said of them.
    pub photos: Vec<(Held<Facts>, Held<Meta>)>,
    /// What searching the photos has found.
    pub faces: Index,
}

impl Gathering {
    /// Every face with a signature, named where a sidecar names it.
    #[must_use]
    pub fn candidates(&self) -> Vec<Candidate> {
        let on = |(facts, meta): &(Held<Facts>, Held<Meta>)| {
            let found = self.faces.get(facts.content).map_or(&[][..], |found| &found.faces);
            found.iter().filter_map(|face| candidate(facts, meta, face)).collect::<Vec<_>>()
        };
        self.photos.iter().flat_map(on).collect()
    }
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
    Grouped(u64, Vec<Group>),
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
            Msg::Grouped(asked, groups) => self.faces.regrouped(asked, groups),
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
        let with = self.catalog.files().filter(|entry| index.are_on(entry.facts.content));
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
        self.faces.asked += 1;
        let gathering = self.gathering();
        if gathering.photos.is_empty() {
            self.faces.groups.clear();
            self.faces.chosen = None;
            return Vec::new();
        }
        vec![Cmd::GroupFaces(gathering)]
    }

    /// Every photo with faces to gather; a virtual copy's faces are its
    /// photo's.
    fn gathering(&self) -> Gathering {
        let faces = self.faces.index.clone();
        let has_faces = |entry: &&Entry| !entry.is_copy() && faces.are_on(entry.facts.content);
        let entries = if faces.is_empty() { &[][..] } else { self.catalog.entries() };
        let photos = entries.par_iter().filter(has_faces);
        let photos = photos.map(|entry| (entry.facts.clone(), entry.meta.clone())).collect();
        Gathering { asked: self.faces.asked, photos, faces }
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
        self.faces.groups.retain(|other| *other != group);
        self.faces.chosen = None;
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

/// The face `spotted` on a photo as one to group, named where a sidecar
/// names it, if it has a signature.
fn candidate(facts: &Facts, meta: &Meta, spotted: &Spotted) -> Option<Candidate> {
    let signature = spotted.signature.clone()?;
    let is_it = |face: &&Face| face.area.is_some_and(|area| same_face(area, spotted.area));
    let named = meta.people.iter().find(is_it);
    Some(Candidate {
        photo: facts.path.clone(),
        area: spotted.area,
        signature,
        name: named.map(|face| face.name.clone()),
        apart: spotted.apart,
    })
}

#[cfg(test)]
mod tests;
