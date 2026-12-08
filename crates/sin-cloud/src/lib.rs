//! Everything that touches the network: signing in to Google, copying photos
//! out of Google Drive, map tiles and the place-name gazetteer. All of it goes
//! through [`http::Transport`], so it is tested without a network.

pub mod drive;
pub mod http;
pub mod oauth;
pub mod places;
pub mod tiles;

#[cfg(test)]
mod testing;
