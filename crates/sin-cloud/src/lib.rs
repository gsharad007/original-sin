//! Everything that touches the network: signing in to Google, copying photos
//! out of Google Drive, map tiles, the place-name gazetteer and the face
//! recognition model. All of it goes through [`http::Transport`], so it is
//! tested without a network.
#![forbid(unsafe_code)]

pub mod checked;
mod clock;
pub mod drive;
pub mod http;
pub mod models;
pub mod oauth;
pub mod places;
pub mod releases;
pub mod tiles;

#[cfg(test)]
mod testing;
