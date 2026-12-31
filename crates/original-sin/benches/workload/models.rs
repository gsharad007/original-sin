//! Photos looked at with the models on this computer.

use std::fs;
use std::path::PathBuf;

use sin_faces::{Detector, Recognizer};
use sin_sight::quality::quality;

use super::photos::looked_at;
use super::{Bench, Done};

fn model(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

pub(super) fn run(bench: &Bench) -> Done {
    faces(bench)?;
    things(bench)?;
    writing(bench)?;
    descriptions(bench)
}

/// A real photo of a person where there is one, as no made-up scene has a
/// face.
fn portrait() -> Done<image::RgbImage> {
    let Some(photo) = sin_fixtures::photo("pair.jpg") else { return Ok(looked_at()) };
    let picture = sin_imaging::picture::decode(&fs::read(&photo)?, &photo);
    Ok(picture.ok_or("the portrait is not read")?.to_rgb8())
}

fn faces(bench: &Bench) -> Done {
    if !bench.wants("faces") {
        return Ok(());
    }
    let (detector, picture) = (Detector::new()?, portrait()?);
    bench.time("faces found", || detector.find(&picture).map(|found| found.len()))?;
    let shown = image::DynamicImage::ImageRgb8(picture.clone());
    bench.time("faces and sharpness judged", || quality(&detector, &shown))?;
    let Some(weights) = model("SIN_FACE_MODEL") else { return Ok(()) };
    let recognizer = Recognizer::from_bytes(&fs::read(weights)?)?;
    let found = detector.find(&picture)?;
    let Some(face) = found.first() else { return Ok(()) };
    bench.time("faces described", || recognizer.describe(&picture, face).is_ok())
}

fn things(bench: &Bench) -> Done {
    let Some(weights) = model("SIN_THINGS_MODEL").filter(|_| bench.wants("things")) else {
        return Ok(());
    };
    let (namer, picture) = (sin_things::Namer::from_bytes(&fs::read(weights)?)?, looked_at());
    bench.time("things named", || namer.name(&picture).is_ok())
}

fn writing(bench: &Bench) -> Done {
    let models = model("SIN_TEXT_FINDER").zip(model("SIN_TEXT_READER"));
    let Some((finder, reader)) = models.filter(|_| bench.wants("text")) else { return Ok(()) };
    let reader = sin_text::Reader::from_bytes(&fs::read(finder)?, &fs::read(reader)?)?;
    let sign = sin_fixtures::photo("sign.jpg").and_then(|sign| Some((fs::read(&sign).ok()?, sign)));
    let picture = sign.and_then(|(bytes, sign)| sin_imaging::picture::decode(&bytes, &sign));
    let picture = picture.map_or_else(looked_at, |sign| sign.to_rgb8());
    bench.time("text read", || reader.read(&picture).is_ok())
}

fn descriptions(bench: &Bench) -> Done {
    let models = model("SIN_CLIP_MODEL").zip(model("SIN_CLIP_VOCABULARY"));
    let Some((checkpoint, words)) = models.filter(|_| bench.wants("described")) else {
        return Ok(());
    };
    let (seer, picture) = (sin_clip::Seer::open(&checkpoint)?, [looked_at()]);
    bench.time("described", || seer.see(&picture))?;
    let reader = sin_clip::Reader::open(&checkpoint, &fs::read(words)?)?;
    bench.time("described in words", || reader.read("two children on a beach at sunset"))
}
