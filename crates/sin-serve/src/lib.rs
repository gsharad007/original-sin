//! The library in the browsers of the phones and computers at home.
//!
//! A small web server, on only while asked for. It answers devices on the
//! same network that know its code, and no others. They can look through
//! the photos, search them and keep copies, and send photos of their own,
//! which wait in a folder until they are imported. They change nothing and
//! are told no path.
//!
//! There is no encryption: a network at home has no names to make
//! certificates for. Whoever can listen in on the network can see what is
//! looked at.
#![forbid(unsafe_code)]

mod address;
mod clock;
mod door;
mod house;
mod inbox;
mod library;
mod listing;
mod pages;
mod pictures;
mod reply;
mod request;
mod routes;
mod server;
mod square;

pub use door::Code;
pub use house::{Tell, Told};
pub use inbox::{take, waiting};
pub use library::Library;
pub use server::Server;
pub use square::square;

#[cfg(test)]
mod tests;
