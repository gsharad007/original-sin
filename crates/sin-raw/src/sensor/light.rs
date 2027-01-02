//! Samples turned into light, a row at a time on every core.

use rayon::prelude::*;

/// Each sample as light from nought to one: less what no light reads
/// there, over the range up to what full light reads. `blacks` has what no
/// light reads along each row, for as many rows as it takes to repeat.
pub(super) fn light(samples: &[u16], (blacks, white): (&[Vec<f32>], f32)) -> Vec<f32> {
    let width = blacks.first().map_or(1, Vec::len).max(1);
    let mut light = vec![0.0; samples.len()];
    let bands = light.par_chunks_mut(width * blacks.len().max(1));
    bands.zip(samples.par_chunks(width * blacks.len().max(1))).for_each(|(light, samples)| {
        let rows = light.chunks_mut(width).zip(samples.chunks(width));
        rows.zip(blacks).for_each(|((light, samples), black)| lit(light, samples, (black, white)));
    });
    light
}

/// One row of samples as light.
fn lit(light: &mut [f32], samples: &[u16], (blacks, white): (&[f32], f32)) {
    for ((light, &sample), black) in light.iter_mut().zip(samples).zip(blacks) {
        *light = ((f32::from(sample) - black) / (white - black).max(1.0)).clamp(0.0, 1.0);
    }
}
