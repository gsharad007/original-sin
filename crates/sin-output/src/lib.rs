//! Writing photos out: exports in other formats, web galleries, print
//! layouts and contact sheets, watermarks, details written back into the
//! files, and the new photos made from others.
#![forbid(unsafe_code)]

pub mod embed;
pub mod export;
pub mod gallery;
pub mod made;
pub mod print;
pub mod sheet;
pub mod watermark;
pub mod writeback;
