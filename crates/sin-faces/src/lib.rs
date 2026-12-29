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
mod signature;
#[cfg(test)]
mod testing;

use tract_onnx::prelude::*;

pub use align::aligned;
pub use detect::{Detector, Found, MIN_SCORE};
pub use eyes::eyes_open;
pub use group::{groups, nearest};
pub use recognise::{Recognizer, SAME_PERSON};
pub use red::{Pupil, red_pupils};
pub use signature::Signature;

pub use sin_model::Error;

type Plan = std::sync::Arc<TypedRunnableModel>;

/// A model read from its ONNX bytes and readied to run.
fn plan(bytes: &[u8]) -> Result<Plan, Error> {
    let model = tract_onnx::onnx().model_for_read(&mut &bytes[..])?;
    Ok(model.into_optimized()?.into_runnable()?)
}
