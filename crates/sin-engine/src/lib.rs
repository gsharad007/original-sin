//! The merge engine: lists a library and a Google Photos Takeout, reads what
//! each file holds, judges each Takeout file against the library and copies
//! the ones it lacks.
#![forbid(unsafe_code)]

mod absolve;
mod apple;
mod beside;
mod cache;
mod cancel;
mod clock;
mod clocks;
mod deepen;
#[cfg(any(test, feature = "fixture"))]
pub mod fixture;
mod gps;
mod index;
mod jpeg;
mod keepsakes;
mod ledger;
mod listing;
mod pixels;
mod preview;
mod probe;
mod progress;
mod read;
mod report;
mod rewritten;
mod roots;
mod said;
mod scan;
mod shot;
mod sidecar;
mod source;
mod unreadable;
mod video;
mod visual;
mod written;

pub use absolve::{Copied, CopyError, Keep, Outcome, absolve};
pub use cancel::{Cancel, Cancelled};
pub use clocks::clock_here;
pub use gps::place_fields;
pub use index::{Index, held_now, index, remembered, scan_file};
pub use pixels::picture_hash;
pub use preview::read_takeout_file;
pub use probe::exif_in;
pub use progress::{Phase, Progress};
pub use report::write_report;
pub use rewritten::{Rewritten, hash_of};
pub use roots::{RootsFailure, choose_roots};
pub use said::said_in;
pub use scan::{Scan, ScanOptions, Thoroughness, scan};
pub use unreadable::Unreadable;
pub use visual::{Decode, MOST_DECODED_BYTES, decoded, visual_hash_of};
pub use written::Written;
