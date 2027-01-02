use super::Catalog;
use crate::entry::Entry;
use crate::held::Held;
use crate::meta::{Edit, Face, Meta, Tag};
use crate::spread::picked;
use crate::when::When;
use crate::wording::{filled, is_pattern};

impl Catalog {
    /// Applies an edit and returns the entries whose metadata really changed,
    /// each with what it held before, so the change can be undone. A
    /// caption fills in what each photo says itself.
    pub fn apply(&mut self, chosen: &[usize], edit: &Edit) -> Vec<(usize, Held<Meta>)> {
        let first = Held::from(edit.applied(&Meta::default()));
        self.say(chosen, |entry| match own(edit, entry) {
            Some(own) => Some(own.applied(&entry.meta).into()),
            None if entry.meta.is_empty() => Some(first.clone()),
            None => Some(edit.applied(&entry.meta).into()),
        })
    }

    /// Says of each chosen photo what `said` gives, if anything, and gives
    /// those it changed, with what was said of each before.
    fn say(
        &mut self,
        chosen: &[usize],
        said: impl Fn(&Entry) -> Option<Held<Meta>> + Sync + Send,
    ) -> Vec<(usize, Held<Meta>)> {
        let now = picked(chosen, |_, &at| {
            let entry = self.entries.get(at)?;
            said(entry).filter(|now| *now != entry.meta).map(|now| (at, now))
        });
        let changed = now.into_iter().filter_map(|(at, now)| Some((at, self.swap(at, now)?)));
        let changed: Vec<_> = changed.collect();
        self.follow_up(&changed);
        changed
    }

    /// Moves the chosen photos' times by `seconds`, as when a camera clock was
    /// wrong. Photos whose time is not known, or only roughly, are left alone. Returns what changed, with
    /// the metadata it replaced.
    pub fn shift_dates(&mut self, chosen: &[usize], seconds: i64) -> Vec<(usize, Held<Meta>)> {
        self.say(chosen, |entry| {
            let moved = entry.local()?.unix().checked_add(seconds)?;
            let taken = When::At(sin_core::LocalSecond::from_unix(moved));
            Some(Edit::Taken(Some(taken)).applied(&entry.meta).into())
        })
    }

    /// Gives every photo with a keyword, or one within it, the new one
    /// instead. Returns what changed, with the metadata it replaced.
    pub fn rename_keyword(&mut self, from: &Tag, to: &Tag) -> Vec<(usize, Held<Meta>)> {
        self.revise(|meta| {
            let renamed = |tag: &Tag| tag.renamed(from, to).unwrap_or_else(|| tag.clone());
            let any = meta.tags.iter().any(|tag| tag.is_within(from));
            any.then(|| Meta { tags: meta.tags.iter().map(renamed).collect(), ..Meta::clone(meta) })
        })
    }

    /// Gives a person another name on every photo they are on. Returns
    /// what changed, with the metadata it replaced.
    pub fn rename_person(&mut self, from: &str, to: &str) -> Vec<(usize, Held<Meta>)> {
        self.revise(|meta| {
            let any = meta.people.iter().any(|face| face.name == from);
            any.then(|| Meta { people: named(&meta.people, from, to), ..Meta::clone(meta) })
        })
    }

    /// Changes every photo that `revised` gives new metadata for.
    fn revise(
        &mut self,
        revised: impl Fn(&Meta) -> Option<Meta> + Sync + Send,
    ) -> Vec<(usize, Held<Meta>)> {
        let all: Vec<usize> = (0..self.len()).collect();
        self.say(&all, |entry| revised(&entry.meta).map(Held::from))
    }

    /// Puts `meta` in place and returns what was there.
    pub fn replace_meta(&mut self, at: usize, meta: impl Into<Held<Meta>>) -> Option<Held<Meta>> {
        let was = (at, self.swap(at, meta.into())?);
        self.follow_up(std::slice::from_ref(&was));
        Some(was.1)
    }

    fn swap(&mut self, at: usize, meta: Held<Meta>) -> Option<Held<Meta>> {
        let entry = self.entries.get_mut(at)?;
        Some(std::mem::replace(&mut entry.meta, meta))
    }
}

/// The edit with the photo's own details in it, for a caption that says
/// where they go. A photo of which none is known keeps the caption it has.
fn own(edit: &Edit, entry: &Entry) -> Option<Edit> {
    let Edit::Caption(Some(text)) = edit else { return None };
    let own = is_pattern(text).then(|| filled(text, entry))?;
    let own = Some(own).filter(|own| !own.is_empty());
    Some(Edit::Caption(own.or_else(|| entry.meta.caption.clone())))
}

/// The faces with everyone called `from` called `to`. Someone named on a
/// photo without a place on it is not named there twice.
fn named(people: &[Face], from: &str, to: &str) -> Vec<Face> {
    let mut renamed: Vec<Face> = people.to_vec();
    for face in renamed.iter_mut().filter(|face| face.name == from) {
        to.clone_into(&mut face.name);
    }
    let (loose, mut placed): (Vec<Face>, _) =
        renamed.into_iter().partition(|face| face.name == to && face.area.is_none());
    if !placed.iter().any(|face| face.name == to) {
        placed.extend(loose.into_iter().next());
    }
    placed
}
