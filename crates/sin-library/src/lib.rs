//! The app's work on local files: opening a library and its sidecars,
//! thumbnails and caches, developing, exporting, printing and making new
//! photos and videos, and devices to import from.
#![forbid(unsafe_code)]

pub mod collage;
pub mod conflicts;
mod details;
pub mod embed;
pub mod export;
pub mod faces;
pub mod folders;
pub mod gallery;
pub mod lenses;
mod library;
mod looks;
pub mod made;
pub mod merge;
pub mod organise;
pub mod panorama;
mod picasa;
pub mod points;
pub mod print;
pub mod prints;
mod pyramid;
pub mod quality;
pub mod red_eye;
pub mod sheet;
mod sidecar;
pub mod things;
pub mod video;
pub mod watch;
pub mod watermark;
pub mod writeback;
pub mod writing;

#[cfg(test)]
mod testing;

pub use details::details;
pub use library::{Opened, open, scans};
pub use looks::{Looks, analyse};
pub use picasa::{PicasaImport, default_contacts, read_picasa};
pub use sidecar::{
    albums_file, copy_sidecar, load_albums, load_shares, read_meta, read_meta_of, read_meta_or,
    save_albums, save_shares, shares_file, sidecar_of, write_meta, write_meta_of,
};
