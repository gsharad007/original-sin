//! What photos say of themselves, as a scan keeps it.

use serde::{Deserialize, Serialize};
use sin_core::{Person, Said};

/// What a photo says of itself, as the scan keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SaidRecord {
    stars: u8,
    rejected: bool,
    label: Option<String>,
    tags: Vec<String>,
    caption: Option<String>,
    people: Vec<(String, Option<[u16; 4]>)>,
    creator: Option<String>,
    copyright: Option<String>,
    edits: Vec<(String, String)>,
}

impl SaidRecord {
    pub(super) fn of(said: &Said) -> Self {
        let people = said.people.iter().map(|p| (p.name.clone(), p.area)).collect();
        Self {
            stars: said.stars,
            rejected: said.rejected,
            label: said.label.clone(),
            tags: said.tags.clone(),
            caption: said.caption.clone(),
            people,
            creator: said.creator.clone(),
            copyright: said.copyright.clone(),
            edits: said.edits.clone(),
        }
    }

    pub(super) fn said(&self) -> Said {
        let person =
            |(name, area): &(String, Option<[u16; 4]>)| Person { name: name.clone(), area: *area };
        Said {
            stars: self.stars,
            rejected: self.rejected,
            label: self.label.clone(),
            tags: self.tags.clone(),
            caption: self.caption.clone(),
            people: self.people.iter().map(person).collect(),
            creator: self.creator.clone(),
            copyright: self.copyright.clone(),
            edits: self.edits.clone(),
        }
    }
}
