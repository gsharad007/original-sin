//! Writing photos out: exports in other formats, web galleries, print
//! layouts and contact sheets, watermarks, the details each file made
//! carries, and the new photos made from others. Originals are only read.
#![forbid(unsafe_code)]

pub mod embed;
pub mod export;
pub mod gallery;
pub mod made;
pub mod print;
pub mod record;
pub mod sheet;
pub mod watermark;
