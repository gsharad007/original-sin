//! Original Sin, the app: a photo library with a merge of Google Photos
//! Takeout into it, drawn with egui. `app` and `model` hold the pure state,
//! `view` draws it and `shell` does the work.
#![forbid(unsafe_code)]

mod app;
/// Whether this processor can run the app.
pub mod cpu;
mod gallery;
/// The merge of a Google Photos Takeout into a library, as pure state:
/// screens, messages and the commands they give.
pub mod model;
mod settings;
pub mod shell;
mod text;
mod theme;
/// Drawing the state, and the messages the user's clicks give.
pub mod view;
