use proptest::prelude::*;
use sin_cast::SaturatingFrom;

use super::super::{Bands, Part};
use super::*;

/// A colour changed one step after another, as its hue asks for.
fn stepped(bands: &Bands, [r, g, b]: [f32; 3]) -> [f32; 3] {
    let high = [r, g, b].into_iter().fold(f32::MIN, f32::max);
    let low = [r, g, b].into_iter().fold(f32::MAX, f32::min);
    let (chroma, lightness) = (high - low, f32::midpoint(high, low));
    if chroma < 1e-3 {
        return [r, g, b];
    }
    let hue = match [r, g, b].into_iter().position(|level| level >= high) {
        Some(0) => ((g - b) / chroma).rem_euclid(6.0) * 60.0,
        Some(1) => ((b - r) / chroma + 2.0) * 60.0,
        _ => ((r - g) / chroma + 4.0) * 60.0,
    };
    let [turn, more, light] = [Part::Hue, Part::Saturation, Part::Lightness].map(|part| {
        let middle = |band: usize| if band < 8 { f32::from(BANDS[band].1) } else { 360.0 };
        let after = (1..=8).find(|&band| middle(band) > hue).unwrap_or(8);
        let share = (hue - middle(after - 1)) / (middle(after) - middle(after - 1));
        let [before, after] = [after - 1, after % 8].map(|band| f32::from(bands.get(band, part)));
        (after - before).mul_add(share, before) / 100.0
    });
    let reach = 255.0 - 2.0f32.mul_add(lightness, -255.0).abs();
    let own = if reach > 1e-3 { (chroma / reach).min(1.0) } else { 0.0 };
    let saturation = (own * (1.0 + more)).clamp(0.0, 1.0);
    let towards = if light > 0.0 { 255.0 - lightness } else { lightness };
    let lightness = (light * 0.5 * saturation).mul_add(towards, lightness);
    painted(turn.mul_add(MOST_TURN, hue).rem_euclid(360.0) / 60.0, saturation, lightness)
}

fn painted(sector: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let chroma = (255.0 - 2.0f32.mul_add(lightness, -255.0).abs()) * saturation;
    let second = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    let colour = match u8::saturating_from(sector) {
        0 => [chroma, second, 0.0],
        1 => [second, chroma, 0.0],
        2 => [0.0, chroma, second],
        3 => [0.0, second, chroma],
        4 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    colour.map(|level| level + lightness - chroma / 2.0)
}

fn change() -> impl Strategy<Value = [i8; 8]> {
    prop::array::uniform8(-100_i8..=100)
}

/// Any colour, and one with two of its levels alike.
fn colour() -> impl Strategy<Value = [f32; 3]> {
    let any = prop::array::uniform3(0.0_f32..=255.0);
    let whole = prop::array::uniform3((0_u8..=255).prop_map(f32::from));
    let alike = (any.clone(), 0_usize..3).prop_map(|(mut rgb, at)| {
        rgb[at] = rgb[(at + 1) % 3];
        rgb
    });
    prop_oneof![any, whole, alike]
}

#[test]
fn only_greys_are_left_be() {
    let turned = Bands { hue: [100; 8], ..Bands::default() }.blend();
    let faint = [5e-4, 0.0, 0.0];
    assert_eq!(turned.apply(faint), faint, "as good as grey");
    let slight = [1e-3, 0.0, 0.0];
    assert_ne!(turned.apply(slight), slight, "has a hue");
}

#[test]
fn black_and_white_have_no_saturation() {
    let found = [(0.0, 0.0), (0.0, 255.0), (10.0, 5.0), (100.0, 127.5)]
        .map(|(chroma, lightness)| saturation_of(chroma, lightness));
    let expected = [0.0, 0.0, 1.0, 100.0 / 255.0];
    let is_near = found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(is_near, "{found:?}, not {expected:?}");
}

proptest! {
    #[test]
    fn a_colour_comes_out_as_it_does_step_by_step(
        (hue, saturation, lightness) in (change(), change(), change()),
        rgb in colour(),
    ) {
        let bands = Bands { hue, saturation, lightness };
        let (found, expected) = (bands.blend().apply(rgb), stepped(&bands, rgb));
        let is_near = found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01);
        prop_assert!(is_near, "{rgb:?}: {found:?}, not {expected:?}");
    }
}
