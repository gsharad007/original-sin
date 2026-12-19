//! The app's work on local files: opening a library and its sidecars,
//! thumbnails and caches, developing, exporting, printing and making new
//! photos and videos, and devices to import from.
#![forbid(unsafe_code)]

pub mod collage;
pub mod conflicts;
mod details;
pub mod folders;
pub mod lenses;
mod library;
pub mod merge;
pub mod organise;
pub mod panorama;
mod picasa;
pub mod prints;
mod pyramid;
mod sidecar;
pub mod video;
pub mod watch;

pub use details::details;
pub use library::{Opened, open, scans};
pub use picasa::{PicasaImport, default_contacts, read_picasa};
pub use sidecar::{
    albums_file, copy_sidecar, load_albums, load_shares, read_meta, read_meta_of, read_meta_or,
    save_albums, save_shares, shares_file, sidecar_of, write_meta, write_meta_of,
};
