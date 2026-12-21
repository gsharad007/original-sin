//! Looking at photos with the on-device models: faces and who they are, the
//! things and text in them, how good each is, red eyes, and a look at the
//! whole library.
#![forbid(unsafe_code)]

pub mod faces;
pub mod looks;
pub mod points;
pub mod quality;
pub mod red_eye;
pub mod things;
pub mod writing;

#[cfg(test)]
mod testing;
