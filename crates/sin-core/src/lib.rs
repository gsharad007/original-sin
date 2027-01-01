//! The pure core of a merge: the facts read from each file, the judge that
//! decides which Takeout files the library already holds, and the plan of
//! copies that follows.
#![forbid(unsafe_code)]

mod alike;
mod among;
mod camera;
mod edited;
mod facts;
mod hash;
mod judge;
mod keepsakes;
mod layout;
mod live;
mod moment;
mod named;
mod place;
mod plan;
mod roots;
mod said;
mod shape;
mod shot;
mod sidecar;
mod verdict;
mod year;

pub use alike::Alike;
pub use among::{judge_among, met_again};
pub use camera::Camera;
pub use edited::Edited;
pub use facts::{Dated, Facts, Google, MediaKind, Merit, is_tucked_away};
pub use hash::{ContentHash, VisualHash};
pub use judge::{judge, only_trashed};
pub use keepsakes::{Extras, Gains, Keepsakes};
pub use layout::Layout;
pub use live::LiveId;
pub use moment::{Fraction, LocalSecond, UtcSecond};
pub use named::Named;
pub use place::Place;
pub use plan::{Action, Choice, CopyJob, Decisions, Plan, SkipReason, is_clip_of};
pub use roots::{Library, Root, Roots, RootsError, Takeout};
pub use said::{Person, Said};
pub use shape::Dimensions;
pub use shot::Shot;
pub use sidecar::{is_sidecar_for, sidecar_names, untitled, untitled_sidecar_names};
pub use verdict::{Doubt, Judgement, Verdict};
pub use year::{year_around, year_of};
