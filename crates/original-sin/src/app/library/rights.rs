//! Who made a photo and who owns it, set by hand or from a saved template,
//! and what copies made for others say about the photo.
//!
//! The creator and copyright are kept in the sidecar like every other
//! detail. Copies (exports, galleries, uploads) carry them in the file,
//! with the caption, tags, stars and date; the place only if asked, since
//! a copy may go anywhere.

use sin_catalog::{Edit, Entry, xmp};

use super::edit::tag_edits;
use super::{Cmd, Field, Library};

/// What copies made for others say about themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyDetails {
    /// Nothing is added.
    Leave,
    /// Everything but where the photo was taken.
    #[default]
    WithoutPlace,
    /// Everything, where it was taken too.
    WithPlace,
}

impl CopyDetails {
    pub const ALL: [Self; 3] = [Self::WithoutPlace, Self::WithPlace, Self::Leave];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Leave => "Nothing",
            Self::WithoutPlace => "Its details, but not where it was taken",
            Self::WithPlace => "Its details and where it was taken",
        }
    }

    /// How the setting is stored.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Leave => "none",
            Self::WithoutPlace => "no-place",
            Self::WithPlace => "all",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|details| details.key() == key).unwrap_or_default()
    }
}

/// Details saved under a name, to set on many photos at once. Those left
/// empty change nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub creator: String,
    pub copyright: String,
    /// The caption, which each photo fills in: `{people} in {place}`.
    pub caption: String,
    /// Keywords to add, with commas between.
    pub keywords: String,
}

impl Template {
    /// The fields that hold what a template says, and what it says there.
    const fn parts(&self) -> [(Field, &String); 4] {
        [
            (Field::Creator, &self.creator),
            (Field::Copyright, &self.copyright),
            (Field::Wording, &self.caption),
            (Field::Keywords, &self.keywords),
        ]
    }

    /// Everything it sets, in one line.
    #[must_use]
    pub fn summary(&self) -> String {
        let said = self.parts().map(|(_, text)| text.as_str());
        let said = said.into_iter().filter(|text| !text.is_empty());
        said.collect::<Vec<_>>().join(" \u{b7} ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    CopyDetails(CopyDetails),
    /// Set the named template's details on the chosen photos.
    Use(String),
    Forget(String),
}

impl Library {
    pub(super) fn rights(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::CopyDetails(details) => {
                self.copy_details = details;
                Vec::new()
            }
            Msg::Use(name) => self.use_template(&name),
            Msg::Forget(name) => {
                self.templates.retain(|template| template.name != name);
                Vec::new()
            }
        }
    }

    /// Saves the details typed under the typed name, replacing a template
    /// of that name.
    pub(super) fn save_template(&mut self, name: &str) -> Vec<Cmd> {
        let typed = |field| self.draft(field).trim().to_owned();
        let template = Template {
            name: name.to_owned(),
            creator: typed(Field::Creator),
            copyright: typed(Field::Copyright),
            caption: typed(Field::Wording),
            keywords: typed(Field::Keywords),
        };
        if template.summary().is_empty() {
            self.notice = Some("Type what to save first, such as a creator.".to_owned());
            return Vec::new();
        }
        self.draft_mut(Field::RightsName).clear();
        self.templates.retain(|kept| kept.name != name);
        self.templates.push(template);
        self.templates.sort_by_key(|template| template.name.to_lowercase());
        Vec::new()
    }

    /// All it says at once, as one step to undo.
    fn use_template(&mut self, name: &str) -> Vec<Cmd> {
        let Some(template) = self.templates.iter().find(|t| t.name == name).cloned() else {
            return Vec::new();
        };
        for (field, text) in template.parts() {
            self.draft_mut(field).clone_from(text);
        }
        let edits = self.given_by(&template);
        self.change(edits)
    }

    /// What a template sets. The caption goes last, as it may say who made
    /// the photo.
    fn given_by(&self, template: &Template) -> Vec<Edit> {
        let some = |text: &str| Some(self.codes.expanded(text)).filter(|text| !text.is_empty());
        let creator = some(&template.creator).map(|text| Edit::Creator(Some(text)));
        let copyright = some(&template.copyright).map(|text| Edit::Copyright(Some(text)));
        let caption = some(&template.caption).map(|text| Edit::Caption(Some(text)));
        let keywords = tag_edits(&self.codes.expanded(&template.keywords));
        [creator, copyright].into_iter().flatten().chain(keywords).chain(caption).collect()
    }

    /// The details a copy of this photo carries, as the setting says.
    pub(super) fn copy_xmp(&self, entry: &Entry) -> Option<String> {
        match self.copy_details {
            CopyDetails::Leave => None,
            CopyDetails::WithoutPlace => xmp::for_copy(entry, false),
            CopyDetails::WithPlace => xmp::for_copy(entry, true),
        }
    }

    /// Typed creator or copyright, set on the chosen photos.
    pub(super) fn commit_rights(&mut self, field: Field, text: String) -> Vec<Cmd> {
        let value = Some(text).filter(|text| !text.is_empty());
        let edit =
            if field == Field::Creator { Edit::Creator(value) } else { Edit::Copyright(value) };
        self.apply_all(&[edit])
    }
}

#[cfg(test)]
mod tests;
