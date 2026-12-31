//! Decoding pictures of every kind the library holds, developing them with
//! their edits, scaling and colour-managing them, and the thumbnails made
//! from them.
#![forbid(unsafe_code)]

pub mod channels;
pub mod clock;
pub mod colour;
pub mod develop;
pub mod files;
pub mod heif;
pub mod jpeg;
pub mod kept;
pub mod laid;
pub mod picture;
pub mod previews;
pub mod scale;
mod small;
pub mod thumbs;
pub mod video;
