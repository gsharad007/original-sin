//! Text in photos, found and read on this computer; no picture leaves it.
//!
//! [`Reader`] runs two models from the OpenCV model zoo (Apache-2.0): DB
//! from PP-OCRv3, which marks where lines of text are, and CRNN, which
//! reads a word as lower-case letters and digits. Each line is split into
//! words at the gaps in its ink before it is read, since the reader knows
//! no space. What comes out is words to search by, not a transcript.

#![forbid(unsafe_code)]

mod find;
mod words;

use std::fmt;
use std::sync::Arc;

use image::{GrayImage, RgbImage, imageops};
use tract_onnx::prelude::*;

use find::{Area, SIDE};
use sin_cast::SaturatingFrom;

/// The most lines read in one picture, largest first: a page of small
/// print is not what photos are searched by.
const MOST_LINES: usize = 40;
/// Lines lower than this, in the picture's pixels, are too small to read.
const SMALLEST: u32 = 8;

/// What went wrong running the models.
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

type Plan = Arc<TypedRunnableModel>;

/// The two models, ready to read the text in pictures.
pub struct Reader {
    finder: Plan,
    reader: Plan,
}

impl Reader {
    /// The reader from the bytes of the model that finds text and the one
    /// that reads it.
    ///
    /// # Errors
    ///
    /// Fails when either model cannot be read.
    pub fn from_bytes(finder: &[u8], reader: &[u8]) -> Result<Self, Error> {
        let finder = tract_onnx::onnx()
            .model_for_read(&mut &finder[..])?
            .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
            .into_optimized()?
            .into_runnable()?;
        let size =
            [1, 1, usize::saturating_from(words::HEIGHT), usize::saturating_from(words::WIDTH)];
        let reader = tract_onnx::onnx()
            .model_for_read(&mut &reader[..])?
            .with_input_fact(0, f32::fact(size).into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { finder, reader })
    }

    /// The words written in the picture, largest line first, each once.
    ///
    /// # Errors
    ///
    /// Fails when a model cannot be run on the picture.
    pub fn read(&self, picture: &RgbImage) -> Result<Vec<String>, Error> {
        let grey = imageops::grayscale(picture);
        let mut found: Vec<String> = Vec::new();
        for line in self.lines(picture)? {
            found.extend(self.line(&grey, line)?);
        }
        let mut seen = std::collections::HashSet::new();
        found.retain(|word| seen.insert(word.clone()));
        Ok(found)
    }

    /// Where the lines of text are in the picture, largest first.
    fn lines(&self, picture: &RgbImage) -> Result<Vec<Area>, Error> {
        let Some((planes, scale)) = find::planes(picture) else { return Ok(Vec::new()) };
        let input = Tensor::from_shape(&[1, 3, SIDE, SIDE], &planes)?;
        let outputs = self.finder.run(tvec!(input.into()))?;
        let map = outputs.first().ok_or_else(|| Error("the finder gave nothing".into()))?;
        let map = map.try_as_plain_ram()?;
        let mut lines = find::lines(map.as_slice::<f32>()?, scale, picture.dimensions());
        lines.retain(|line| line.height() >= SMALLEST);
        lines.truncate(MOST_LINES);
        Ok(lines)
    }

    /// The words the reader is sure of in one line of the picture.
    fn line(&self, grey: &GrayImage, line: Area) -> Result<Vec<String>, Error> {
        let crop = cut(grey, line);
        let mut read = Vec::new();
        for word in words::words(&crop) {
            if let Some(word) = self.word(&cut(&crop, word))? {
                read.push(word);
            }
        }
        Ok(read)
    }

    /// The word in a word's picture, if the reader is sure of it.
    fn word(&self, picture: &GrayImage) -> Result<Option<String>, Error> {
        let Some(planes) = words::planes(picture) else { return Ok(None) };
        let size =
            [1, 1, usize::saturating_from(words::HEIGHT), usize::saturating_from(words::WIDTH)];
        let input = Tensor::from_shape(&size, &planes)?;
        let outputs = self.reader.run(tvec!(input.into()))?;
        let scores = outputs.first().ok_or_else(|| Error("the reader gave nothing".into()))?;
        let classes = scores.shape().last().copied().unwrap_or(1).max(1);
        let scores = scores.try_as_plain_ram()?;
        Ok(words::decode(scores.as_slice::<f32>()?, classes))
    }
}

/// The part of a picture inside a box.
fn cut(picture: &GrayImage, area: Area) -> GrayImage {
    imageops::crop_imm(picture, area.left, area.top, area.width(), area.height()).to_image()
}

#[cfg(test)]
mod tests;
