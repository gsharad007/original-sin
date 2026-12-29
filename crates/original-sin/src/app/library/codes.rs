//! Short codes for what is typed often: `=ak=` in a caption, a keyword or
//! a name becomes what it stands for.

use super::{Cmd, Field, Library};

/// The codes kept, as typed: one a line, the code and then what it stands
/// for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Codes {
    pub kept: String,
    /// What is typed so far while the dialog is open.
    pub typing: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Ask,
    Type(String),
    Confirm,
    Cancel,
}

/// Each code and what it stands for; a line that says no more than a code
/// is left out.
fn read(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let (code, stands) = line.trim().split_once(char::is_whitespace)?;
        Some((code.trim_matches('='), stands.trim()))
    })
}

impl Codes {
    /// The text with each code in it, `=ak=`, replaced by what it stands
    /// for. A code that is not known stays as it is.
    #[must_use]
    pub fn expanded(&self, text: &str) -> String {
        let expand =
            |text: String, (code, stands): (&str, &str)| text.replace(&format!("={code}="), stands);
        read(&self.kept).filter(|(code, _)| !code.is_empty()).fold(text.to_owned(), expand)
    }

    /// How many codes what is typed holds, and the first line that says
    /// none.
    #[must_use]
    pub fn typed(&self) -> (usize, Option<&str>) {
        let text = self.typing.as_deref().unwrap_or_default();
        let empty = |line: &&str| !line.trim().is_empty() && read(line).next().is_none();
        (read(text).count(), text.lines().find(empty))
    }
}

/// The fields whose words are put on photos.
const ON_PHOTOS: [Field; 6] =
    [Field::Tag, Field::Person, Field::Caption, Field::Creator, Field::Copyright, Field::Note];

impl Library {
    pub(super) fn code(&mut self, msg: Msg) -> Vec<Cmd> {
        let codes = &mut self.codes;
        match msg {
            Msg::Ask => codes.typing = Some(codes.kept.clone()),
            Msg::Type(text) => codes.typing = Some(text),
            Msg::Confirm => codes.kept = codes.typing.take().unwrap_or_default(),
            Msg::Cancel => codes.typing = None,
        }
        Vec::new()
    }

    /// What is typed into a field, with the codes in it replaced if it is
    /// put on photos.
    pub(super) fn typed_into(&mut self, field: Field) -> String {
        let text = self.draft_mut(field).trim().to_owned();
        if ON_PHOTOS.contains(&field) { self.codes.expanded(&text) } else { text }
    }
}

#[cfg(test)]
mod tests;
