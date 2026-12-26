use super::Catalog;
use crate::entry::Entry;
use crate::meta::{Edit, Face, Meta, Tag};
use crate::when::When;
use crate::wording::{filled, is_pattern};

impl Catalog {
    /// Applies an edit and returns the entries whose metadata really changed,
    /// each with what it held before, so the change can be undone. A
    /// caption fills in what each photo says itself.
    pub fn apply(&mut self, chosen: &[usize], edit: &Edit) -> Vec<(usize, Meta)> {
        let changed = chosen.iter().filter_map(|&at| {
            let entry = self.entries.get_mut(at)?;
            let changed = own(edit, entry).as_ref().unwrap_or(edit).applied(&entry.meta);
            (changed != entry.meta).then(|| (at, std::mem::replace(&mut entry.meta, changed)))
        });
        let changed: Vec<(usize, Meta)> = changed.collect();
        if !changed.is_empty() && matches!(edit, Edit::Place(_) | Edit::Taken(_)) {
            self.forget_found();
        }
        changed
    }

    /// Moves the chosen photos' times by `seconds`, as when a camera clock was
    /// wrong. Photos whose time is not known, or only roughly, are left alone. Returns what changed, with
    /// the metadata it replaced.
    pub fn shift_dates(&mut self, chosen: &[usize], seconds: i64) -> Vec<(usize, Meta)> {
        let shifted = |entry: &Entry| {
            let moved = entry.local()?.unix().checked_add(seconds)?;
            Some(When::At(sin_core::LocalSecond::from_unix(moved)))
        };
        let edits = chosen
            .iter()
            .filter_map(|&at| Some((at, Edit::Taken(Some(shifted(self.entries.get(at)?)?)))));
        let edits: Vec<(usize, Edit)> = edits.collect();
        edits.iter().flat_map(|(at, edit)| self.apply(&[*at], edit)).collect()
    }

    /// Gives every photo with a keyword, or one within it, the new one
    /// instead. Returns what changed, with the metadata it replaced.
    pub fn rename_keyword(&mut self, from: &Tag, to: &Tag) -> Vec<(usize, Meta)> {
        self.revise(|meta| {
            let renamed = |tag: &Tag| tag.renamed(from, to).unwrap_or_else(|| tag.clone());
            let any = meta.tags.iter().any(|tag| tag.is_within(from));
            any.then(|| Meta { tags: meta.tags.iter().map(renamed).collect(), ..meta.clone() })
        })
    }

    /// Gives a person another name on every photo they are on. Returns
    /// what changed, with the metadata it replaced.
    pub fn rename_person(&mut self, from: &str, to: &str) -> Vec<(usize, Meta)> {
        self.revise(|meta| {
            let any = meta.people.iter().any(|face| face.name == from);
            any.then(|| Meta { people: named(&meta.people, from, to), ..meta.clone() })
        })
    }

    /// Changes every photo that `revised` gives new metadata for.
    fn revise(&mut self, revised: impl Fn(&Meta) -> Option<Meta>) -> Vec<(usize, Meta)> {
        let entries = self.entries.iter_mut().enumerate();
        let changed = entries.filter_map(|(at, entry)| {
            let meta = revised(&entry.meta).filter(|meta| *meta != entry.meta)?;
            Some((at, std::mem::replace(&mut entry.meta, meta)))
        });
        changed.collect()
    }

    /// Puts `meta` in place and returns what was there.
    pub fn replace_meta(&mut self, at: usize, meta: Meta) -> Option<Meta> {
        let entry = self.entries.get_mut(at)?;
        let moved = (entry.meta.place, entry.meta.taken) != (meta.place, meta.taken);
        let was = std::mem::replace(&mut entry.meta, meta);
        if moved {
            self.forget_found();
        }
        Some(was)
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
