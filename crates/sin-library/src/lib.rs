//! A library on disk: opening it, its sidecars and albums, its folders and
//! the photos moved between them, watching them for changes, lens profiles,
//! and importing from Picasa and Google Takeout.
#![forbid(unsafe_code)]

pub mod away;
pub mod conflicts;
mod details;
pub mod folders;
pub mod lenses;
mod library;
mod making;
pub mod organise;
mod picasa;
mod retold;
mod sidecar;
pub mod takeout;
pub mod watch;

pub use details::details;
pub use library::{Cached, Opened, open, scans};
pub use making::{Told, told};
pub use picasa::{PicasaImport, default_contacts, read_picasa};
pub use retold::{Retold, retold};
pub use sidecar::{
    albums_file, copy_sidecar, load_albums, load_shares, read_meta, read_meta_of, read_meta_or,
    save_albums, save_shares, shares_file, sidecar_of, tell_making, write_meta, write_meta_of,
};
