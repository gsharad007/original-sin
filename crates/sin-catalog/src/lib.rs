//! The pure catalog: every photo with what the user keeps about it, the edits
//! and how they are drawn, search, albums, places, events and trips; no files
//! or network.
#![forbid(unsafe_code)]

mod albums;
mod catalog;
mod copies;
pub mod develop;
mod duplicates;
mod entry;
pub mod events;
pub mod gpx;
pub mod growing;
mod held;
pub mod highlights;
pub mod history;
pub mod lenses;
mod likeness;
pub mod making;
pub mod map;
mod meta;
mod moves;
pub mod naming;
pub mod picasa;
pub mod picks;
pub mod places;
pub mod quality;
mod query;
pub mod question;
pub mod shares;
mod spread;
pub mod stacks;
#[cfg(test)]
mod testing;
mod timeline;
pub mod trips;
pub mod when;
pub mod wording;
mod xml;
pub mod xmp;

pub use albums::{Albums, Relatives};
pub use catalog::{Bounds, Catalog, Collection, Country, Overview, Relocated, Sort, SortKey, Year};
pub use copies::{Copies, Kin};
pub use develop::{Adjust, Develop};
pub use entry::{Entry, PlaceName};
pub use events::Event;
pub use held::Held;
pub use likeness::Likeness;
pub use making::{Making, Original};
pub use meta::{Area, Edit, Face, Flag, Label, Meta, Rating, Rotation, Tag};
pub use moves::Moves;
pub use quality::Quality;
pub use query::Query;
pub use question::Question;
pub use shares::Shares;
pub use stacks::{Part, Stacks};
pub use trips::Trip;
pub use when::When;
