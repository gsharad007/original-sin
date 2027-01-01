//! Tone and colour: a table for each channel, then the colour step, then
//! each band of hues.

use sin_cast::{NearestFrom, SaturatingFrom, parted};
use sin_catalog::develop::{Bands, Develop, Grade, Levels};

use super::chain::Tool;
use super::tile::{Tile, held};
use crate::channels::each;

/// The tone tables of a recipe and what follows them.
pub(super) struct Tone<'a> {
    /// What each of the evenly spaced levels becomes, and how much further
    /// the next goes.
    tables: [Vec<[f32; 2]>; 3],
    grade: Option<Grade>,
    bands: Option<&'a Bands>,
}

impl<'a> Tone<'a> {
    /// The recipe's tone, unless it leaves the picture as it is. `small` is
    /// a copy of the picture, needed only by the automatic fixes.
    pub(super) fn new(recipe: &'a Develop, small: Option<&Tile>) -> Option<Self> {
        if recipe.tone_is_untouched() {
            return None;
        }
        let levels = small.map_or([[0; 256]; 3], levels_of);
        let grade = recipe.grade();
        let bands = (!recipe.bands.is_none()).then_some(&recipe.bands);
        let grade = (!grade.is_neutral()).then_some(grade);
        Some(Self {
            tables: recipe.fine_tables(&levels).each_ref().map(|table| stepped(table)),
            grade,
            bands,
        })
    }
}

impl Tool for Tone<'_> {
    fn work(&self, tile: &mut Tile) {
        for (plane, table) in tile.rgb.iter_mut().zip(&self.tables) {
            toned(plane, table);
        }
        if let Some(grade) = &self.grade {
            let mix = grade.mix();
            tile.each(|_, rgb| each(mix.apply(rgb), held));
        }
        if let Some(bands) = self.bands {
            let blend = bands.blend();
            tile.each(|_, rgb| blend.apply(rgb));
        }
    }
}

/// Changes every level to what the table makes of it.
fn toned(plane: &mut [f32], table: &[[f32; 2]]) {
    let steps = f32::nearest_from(table.len().saturating_sub(1)) / 255.0;
    for level in plane {
        *level = read(table, *level * steps);
    }
}

/// Each entry of a table with the step to the next.
fn stepped(table: &[f32]) -> Vec<[f32; 2]> {
    let last = table.last().copied().unwrap_or_default();
    let next = table.iter().skip(1).copied().chain([last]);
    table.iter().zip(next).map(|(&here, next)| [here, next - here]).collect()
}

/// A table read `at` entries along it, between the two nearest.
fn read(table: &[[f32; 2]], at: f32) -> f32 {
    let (index, share) = parted(at);
    let [here, step] = table.get(index).copied().unwrap_or_default();
    share.mul_add(step, here)
}

/// How many pixels sit at each 8-bit level of red, green and blue.
pub(super) fn levels_of(tile: &Tile) -> Levels {
    tile.rgb.each_ref().map(|plane| {
        plane.iter().fold([0; 256], |mut found, level| {
            if let Some(count) = found.get_mut(usize::saturating_from(level.min(255.0))) {
                *count += 1;
            }
            found
        })
    })
}
