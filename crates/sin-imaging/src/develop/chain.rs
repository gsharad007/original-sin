//! A photo's edits as a chain of tools, each working on one tile after the
//! last.
//!
//! A tool that must know the whole picture, its haze or its darkest tones,
//! measures a small copy of it that the tools before it have worked on.
//! So the photo looks the same at every size, and a part of it looks as it
//! does in the whole.

use std::borrow::Cow;

use image::{DynamicImage, GenericImageView as _, ImageBuffer, Pixel, Rgba};
use sin_catalog::develop::Develop;

use super::camera::Camera;
use super::detail::{clarity::Clarity, haze::Haze, noise::Noise};
use super::effects::looks::{Filter, Focal, Vignette, Wash};
use super::effects::{Glow, Grain, SoftFocus};
use super::local::Areas;
use super::reshape::Shape;
use super::sharpen::Sharpen;
use super::tile::{Part, Tile, assembled};
use super::tone::Tone;
use super::{Level, prescaled};

/// The longest side of the small copy that is measured.
const MEASURED_SIDE: u32 = 512;

/// One step of an edit.
pub(super) trait Tool: Sync {
    /// How many pixels round a tile it reads to work on it.
    fn margin(&self) -> u32 {
        0
    }

    /// Works on a tile. Its outer [`Self::margin`] may come out wrong.
    fn work(&self, tile: &mut Tile);
}

/// The camera picture in the shape the edits give it, before any tool.
struct Shot<'a> {
    camera: Camera<'a>,
    shape: Shape,
}

impl<'a> Shot<'a> {
    fn new(image: &'a DynamicImage, recipe: &Develop, side: Option<u32>) -> Self {
        let scaled = prescaled(image, recipe, side).map_or(Cow::Borrowed(image), Cow::Owned);
        let camera = Camera::new(scaled, recipe);
        let shape = Shape::new(recipe, (camera.size(), image.dimensions()), side);
        Self { camera, shape }
    }

    fn tile(&self, part: Part) -> Tile {
        self.shape.tile(&self.camera, part)
    }
}

/// A photo ready to be drawn with its edits, all of it or a part.
pub struct Drawing<'a> {
    shot: Shot<'a>,
    tools: Vec<Box<dyn Tool + 'a>>,
}

impl<'a> Drawing<'a> {
    /// The photo as its recipe says, scaled down to fit in a square of
    /// `side` when one is given. Never enlarged.
    #[must_use]
    pub fn new(image: &'a DynamicImage, recipe: &'a Develop, side: Option<u32>) -> Self {
        let shot = Shot::new(image, recipe, side);
        let (full, _) = recipe.shape(f64::from(image.width()), f64::from(image.height()));
        let scale = (f64::from(shot.shape.size.0) / full.max(1.0)).min(1.0);
        let small = measures(recipe).then(|| measured(shot.camera.picture(), recipe));
        Self { tools: tools(recipe, scale, small), shot }
    }

    /// The size it is drawn at.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        self.shot.shape.size
    }

    /// A part of it, the same as that part of the whole.
    #[must_use]
    pub fn part<L: Level>(&self, part: Part) -> ImageBuffer<Rgba<L>, Vec<L>>
    where
        Rgba<L>: Pixel<Subpixel = L>,
    {
        let margin = self.tools.iter().map(|tool| tool.margin()).sum();
        assembled(part.within(self.size()), |part| {
            let mut tile = self.shot.tile(part.grown(margin, self.size()));
            self.tools.iter().for_each(|tool| tool.work(&mut tile));
            tile
        })
    }

    /// All of it.
    #[must_use]
    pub fn whole<L: Level>(&self) -> ImageBuffer<Rgba<L>, Vec<L>>
    where
        Rgba<L>: Pixel<Subpixel = L>,
    {
        self.part(Part::all(self.size()))
    }
}

/// Whether a tool the recipe asks for must know the whole picture.
const fn measures(recipe: &Develop) -> bool {
    let effects = &recipe.effects;
    recipe.auto_contrast
        || recipe.auto_colour
        || recipe.dehaze != 0
        || recipe.clarity != 0
        || effects.soft_focus > 0
        || effects.glow > 0
}

/// The small copy that is measured, before any tool. `picture` is the
/// camera picture with its red-eye and patches put right.
pub(super) fn measured(picture: &DynamicImage, recipe: &Develop) -> Tile {
    let shaped = Develop { red_eye: Vec::new(), patches: Vec::new(), ..recipe.clone() };
    let shot = Shot::new(picture, &shaped, Some(MEASURED_SIDE));
    shot.tile(Part::all(shot.shape.size))
}

/// The recipe's tools in the order they work: noise reduction and
/// dehazing, tone and colour, clarity, local adjustments, the effects,
/// sharpening, and grain, which is not sharpened itself.
fn tools<'a>(recipe: &'a Develop, scale: f64, small: Option<Tile>) -> Vec<Box<dyn Tool + 'a>> {
    let effects = &recipe.effects;
    let mut chain = Chain { tools: Vec::new(), small };
    chain.add(Noise::new(recipe.noise, scale));
    chain.measuring(|small| Haze::new(recipe.dehaze, small));
    let tone = Tone::new(recipe, chain.small.as_ref());
    chain.add(tone);
    chain.measuring(|small| Clarity::new(recipe.clarity, small));
    chain.add(Areas::new(recipe));
    chain.measuring(|small| SoftFocus::new(effects.soft_focus, small));
    chain.measuring(|small| Glow::new(effects.glow, small));
    chain.small = None;
    chain.add(Filter::new(effects.filter));
    chain.add(Wash::new(effects.tint));
    chain.add(Focal::new(recipe));
    chain.add(Vignette::new(effects.vignette));
    chain.add(Sharpen::new(recipe.sharpen));
    chain.add(Grain::new(effects.grain));
    chain.tools
}

struct Chain<'a> {
    tools: Vec<Box<dyn Tool + 'a>>,
    /// The small copy as the tools so far leave it, while it is needed.
    small: Option<Tile>,
}

impl<'a> Chain<'a> {
    /// Adds a tool, if it is asked for.
    fn add(&mut self, tool: Option<impl Tool + 'a>) {
        let Some(tool) = tool else { return };
        if let Some(small) = &mut self.small {
            tool.work(small);
        }
        self.tools.push(Box::new(tool));
    }

    /// Adds a tool that measures the picture.
    fn measuring<T: Tool + 'a>(&mut self, make: impl FnOnce(&Tile) -> Option<T>) {
        let tool = self.small.as_ref().and_then(make);
        self.add(tool);
    }
}

#[cfg(test)]
mod tests;
