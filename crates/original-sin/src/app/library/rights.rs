//! Who made a photo and who owns it, set by hand or from a saved template,
//! and what copies made for others say about the photo.
//!
//! The creator and copyright are kept in the sidecar like every other
//! detail. Copies (exports, galleries, uploads) carry them in the file,
//! with the caption, tags, stars and date; the place only if asked, since
//! a copy may go anywhere.

use sin_catalog::{Edit, Entry, xmp};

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

/// A creator and copyright saved under a name, to set on many photos at
/// once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub creator: String,
    pub copyright: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    CopyDetails(CopyDetails),
    /// Set the named template's creator and copyright on the chosen photos.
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

    /// Saves the creator and copyright typed under the typed name,
    /// replacing a template of that name.
    pub(super) fn save_template(&mut self, name: &str) -> Vec<Cmd> {
        let template = Template {
            name: name.to_owned(),
            creator: self.draft(Field::Creator).trim().to_owned(),
            copyright: self.draft(Field::Copyright).trim().to_owned(),
        };
        if template.creator.is_empty() && template.copyright.is_empty() {
            self.notice = Some("Type a creator or a copyright to save first.".to_owned());
            return Vec::new();
        }
        self.draft_mut(Field::RightsName).clear();
        self.templates.retain(|kept| kept.name != name);
        self.templates.push(template);
        self.templates.sort_by_key(|template| template.name.to_lowercase());
        Vec::new()
    }

    /// Both fields at once, as one step to undo.
    fn use_template(&mut self, name: &str) -> Vec<Cmd> {
        let Some(template) = self.templates.iter().find(|t| t.name == name).cloned() else {
            return Vec::new();
        };
        let some = |text: String| Some(text).filter(|text| !text.is_empty());
        self.draft_mut(Field::Creator).clone_from(&template.creator);
        self.draft_mut(Field::Copyright).clone_from(&template.copyright);
        let edits =
            [Edit::Creator(some(template.creator)), Edit::Copyright(some(template.copyright))];
        self.apply_all(&edits)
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
