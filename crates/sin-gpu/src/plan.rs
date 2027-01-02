//! What the shader needs from a recipe, worked out on the CPU: where the
//! developed picture lies on the photo, the tone tables, the colour step
//! and the sharpening.

use sin_cast::{NearestFrom, pixel_count};
use sin_catalog::develop::{Develop, Finish, Levels};

/// How a recipe is drawn on the card.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The developed picture's size in pixels.
    pub size: (u32, u32),
    /// Where its top-left corner falls on the photo, and the steps across
    /// and down its whole width and height, as fractions of the photo.
    pub corners: [[f32; 2]; 3],
    /// One table per channel, of levels from 0 to 255 that keep their
    /// fractions, read between entries as the CPU's 16 bits are.
    pub tables: [[f32; 256]; 3],
    /// How much more colourful the picture is made: one leaves it as it is.
    pub saturation: f32,
    /// How much warmer the picture is made, in levels of 255 added to red and
    /// taken from blue.
    pub warmth: f32,
    /// The look the picture is finished in.
    pub finish: Finish,
    /// How far each pixel is pushed from its blurred surroundings.
    pub sharpen: f32,
    /// Whether each pixel averages four samples, as it should when the
    /// picture is drawn smaller than the photo.
    pub spread: bool,
}

/// The size of the shader's uniform block, in bytes.
pub(crate) const UNIFORMS: usize = 64;

impl Plan {
    /// For `recipe` on a photo of `width` by `height`, scaled down to fit
    /// in a square of `side`, never enlarged. `levels` are the counts of
    /// the part shown, needed only by the automatic fixes. `None` when the
    /// card cannot draw the recipe: red-eye and the effects stay on the CPU.
    #[must_use]
    pub fn new(
        recipe: &Develop,
        (width, height): (u32, u32),
        side: Option<u32>,
        levels: &Levels,
    ) -> Option<Self> {
        if recipe.needs_the_cpu() || width == 0 || height == 0 {
            return None;
        }
        let photo = (f64::from(width), f64::from(height));
        let shape = recipe.shape(photo.0, photo.1);
        let drawn = fitted(shape, side);
        let spread = f64::from(drawn.0) < 0.8 * shape.0;
        // WHY: a crop drawn at its own size begins on a whole pixel, as the CPU's does, so that none is blurred
        let whole = recipe.cropped((width, height)).filter(|(_, size)| !spread && *size == drawn);
        let (saturation, warmth, finish) = recipe.grade().parts();
        Some(Self {
            size: drawn,
            corners: whole.map_or_else(|| corners(recipe, photo), |part| snapped(part, photo)),
            tables: recipe.level_tables(levels),
            saturation,
            warmth,
            finish,
            sharpen: f32::from(recipe.sharpen) / 50.0,
            spread,
        })
    }

    /// The uniform block, laid out as the shader reads it.
    pub(crate) fn uniforms(&self) -> [u8; UNIFORMS] {
        let [origin, across, down] = self.corners;
        let pixel = self.size.map_pair(|side| 1.0 / single(f64::from(side.max(1))));
        let finish = match self.finish {
            Finish::Colour => 0_u32,
            Finish::BlackWhite => 1,
            Finish::Sepia => 2,
        };
        let floats = [origin, across, down, pixel].concat();
        let rest = [self.saturation, self.warmth, f32::from_bits(finish), self.sharpen];
        let spread = if self.spread { 1.0 } else { 0.0 };
        let all = floats.into_iter().chain(rest).chain([spread, 0.0, 0.0, 0.0]);
        let mut bytes = [0; UNIFORMS];
        for (slot, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(all) {
            *slot = value.to_le_bytes();
        }
        bytes
    }

    /// The tables as a row of 256 RGBA pixels of 32-bit floats, in bytes.
    pub(crate) fn table_pixels(&self) -> Vec<u8> {
        let [red, green, blue] = &self.tables;
        red.iter()
            .zip(green)
            .zip(blue)
            .flat_map(|((&red, &green), &blue)| [red, green, blue, 255.0])
            .flat_map(f32::to_le_bytes)
            .collect()
    }
}

/// The photo's corner and the steps across and down the developed picture,
/// in fractions of the photo. Cropping and straightening are both a turn,
/// a stretch and a shift, so three points say it all.
fn corners(recipe: &Develop, (width, height): (f64, f64)) -> [[f32; 2]; 3] {
    let mapping = recipe.mapping(width, height);
    let at = |point| {
        let (x, y) = mapping.source(point);
        [single(x / width), single(y / height)]
    };
    let (origin, right, below) = (at((0.0, 0.0)), at((1.0, 0.0)), at((0.0, 1.0)));
    let step = |to: [f32; 2]| [to[0] - origin[0], to[1] - origin[1]];
    [origin, step(right), step(below)]
}

/// As [`corners`], for a part of whole pixels, its corner and its size.
fn snapped((corner, size): ((u32, u32), (u32, u32)), (width, height): (f64, f64)) -> [[f32; 2]; 3] {
    let share = |(x, y): (u32, u32)| [single(f64::from(x) / width), single(f64::from(y) / height)];
    let [across, down] = share(size);
    [share(corner), [across, 0.0], [0.0, down]]
}

/// The developed picture's size, scaled down into `side`.
fn fitted((width, height): (f64, f64), side: Option<u32>) -> (u32, u32) {
    let factor = side.map_or(1.0, |side| (f64::from(side) / width.max(height)).min(1.0));
    (pixel_count(width * factor), pixel_count(height * factor))
}

trait Pair<T> {
    fn map_pair<U>(self, f: impl Fn(T) -> U) -> [U; 2];
}

impl<T> Pair<T> for (T, T) {
    fn map_pair<U>(self, f: impl Fn(T) -> U) -> [U; 2] {
        [f(self.0), f(self.1)]
    }
}

fn single(value: f64) -> f32 {
    f32::nearest_from(value)
}

#[cfg(test)]
mod tests {
    use sin_catalog::develop::{Adjust, Crop, Spot};

    use super::*;

    const FLAT: Levels = [[1; 256]; 3];

    #[test]
    fn an_untouched_photo_is_drawn_whole_and_fitted() {
        let plan = Plan::new(&Develop::default(), (4000, 3000), Some(2000), &FLAT).expect("plan");
        assert_eq!(plan.size, (2000, 1500));
        assert_eq!(plan.corners, [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
        assert!(plan.spread, "shrunk to half, so each pixel averages");
        let same = Plan::new(&Develop::default(), (400, 300), Some(2000), &FLAT).expect("plan");
        assert_eq!((same.size, same.spread), ((400, 300), false), "never enlarged");
    }

    #[test]
    fn crops_and_straightening_move_the_corners() {
        let crop = Crop::new(0.25, 0.0, 0.75, 0.5);
        let recipe = Develop { crop, ..Develop::default() };
        let plan = Plan::new(&recipe, (400, 200), None, &FLAT).expect("plan");
        assert_eq!(plan.size, (200, 100));
        assert_eq!(plan.corners, [[0.25, 0.0], [0.5, 0.0], [0.0, 0.5]]);
        let mut tilted = Develop::default();
        Adjust::Straighten(10).apply(&mut tilted);
        let plan = Plan::new(&tilted, (400, 400), None, &FLAT).expect("plan");
        let [origin, across, _] = plan.corners;
        let inside = (0.0..1.0).contains(&origin[0]) && (0.0..1.0).contains(&origin[1]);
        assert!(inside && origin != [0.0, 0.0] && across[1] != 0.0, "turned, inside the photo");
    }

    #[test]
    fn red_eye_and_empty_photos_stay_on_the_cpu() {
        let spot = Spot::new(0.5, 0.5, 0.1).expect("spot");
        let recipe = Develop { red_eye: vec![spot], ..Develop::default() };
        assert!(Plan::new(&recipe, (10, 10), None, &FLAT).is_none());
        assert!(Plan::new(&Develop::default(), (0, 10), None, &FLAT).is_none());
    }

    #[test]
    fn the_uniforms_and_tables_are_laid_out_for_the_shader() {
        let recipe = Develop { finish: Finish::Sepia, sharpen: 50, ..Develop::default() };
        let plan = Plan::new(&recipe, (100, 50), None, &FLAT).expect("plan");
        let bytes = plan.uniforms();
        let word = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| bytes[4 * at + i]));
        assert_eq!(word(2), 1.0_f32.to_bits(), "a whole width across");
        assert_eq!(word(6), 0.01_f32.to_bits(), "one pixel of a hundred");
        assert_eq!((word(10), word(11)), (2, 1.0_f32.to_bits()), "sepia, sharpened by one");
        let bytes = plan.table_pixels();
        let at = |index: usize| f32::from_le_bytes([0, 1, 2, 3].map(|i| bytes[4 * index + i]));
        assert_eq!(
            (bytes.len(), [800, 801, 802, 803].map(at)),
            (4096, [200.0, 200.0, 200.0, 255.0])
        );
    }
}
