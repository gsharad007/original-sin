//! Videos: playing them, trimming them and making slideshows of photos.
//!
//! The work is done by the `ffmpeg` program that `sin_imaging::video`
//! finds; without it, these report that videos cannot be made.
#![forbid(unsafe_code)]

pub mod play;
pub mod slideshow;
pub use slideshow::grow;
pub mod trim;
