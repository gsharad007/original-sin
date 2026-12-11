//! Faces found and told apart on this computer; no picture leaves it.
//!
//! [`Detector`] finds faces with YuNet, which ships with the app,
//! [`eyes_open`] says whether a face's eyes are open, and [`red_pupils`]
//! finds pupils a flash turned red.
//! [`Recognizer`] turns each face into a [`Signature`] with SFace, a model
//! downloaded once on request, and [`groups`] gathers the signatures that
//! look like the same person.

#![forbid(unsafe_code)]

mod align;
mod detect;
mod eyes;
mod group;
mod recognise;
mod red;

use std::fmt;

use tract_onnx::prelude::*;

pub use align::aligned;
pub use detect::{Detector, Found, MIN_SCORE};
pub use eyes::eyes_open;
pub use group::{groups, nearest};
pub use recognise::{Recognizer, SAME_PERSON, Signature};
pub use red::{Pupil, red_pupils};

/// What went wrong running a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<TractError> for Error {
    fn from(error: TractError) -> Self {
        Self(format!("{error:#}"))
    }
}

type Plan = std::sync::Arc<TypedRunnableModel>;

/// A model read from its ONNX bytes and readied to run.
fn plan(bytes: &[u8]) -> Result<Plan, Error> {
    let model = tract_onnx::onnx().model_for_read(&mut &bytes[..])?;
    Ok(model.into_optimized()?.into_runnable()?)
}
