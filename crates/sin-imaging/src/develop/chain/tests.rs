use image::{RgbaImage, imageops};
use sin_catalog::develop::{Adjust, Area, Crop, Effect, Local, Optic, Patch, Point, Spot, Tint};

use super::*;
use crate::develop::tests::{compared, recipe};
use crate::develop::{Deep, developed};

/// A scene with broad light and shade, edges and a fine pattern.
fn scene(width: u32, height: u32) -> DynamicImage {
    let picture = RgbaImage::from_fn(width, height, |x, y| {
        let far = if y < height / 3 { 70 } else { 0 };
        let light = 40 + x * 120 / width + far;
        let fine = ((x / 5 + y / 7) % 2) * 18 + (x * 7 + y * 13) % 9;
        let level = |value: u32| u8::try_from(value.min(255)).unwrap_or(u8::MAX);
        Rgba([level(light + fine), level(light), level(light + far - fine / 2), 255])
    });
    DynamicImage::ImageRgba8(picture)
}

/// Every tool on its own, then all of them together.
fn recipes() -> Vec<Develop> {
    let spot = Spot::new(0.4, 0.6, 0.2).expect("spot");
    let mut each = vec![
        Adjust::Exposure(20),
        Adjust::Saturation(40),
        Adjust::AutoContrast(true),
        Adjust::Noise(70),
        Adjust::Dehaze(50),
        Adjust::Dehaze(-40),
        Adjust::Clarity(60),
        Adjust::Sharpen(50),
        Adjust::Straighten(35),
        Adjust::Crop(Crop::new(0.1, 0.05, 0.9, 0.85)),
        Adjust::AddLocal(Local::new(Area::Radial { spot, outside: true })),
        Adjust::AddPatch(Patch::copy(spot, Point::new(0.8, 0.3).expect("point"))),
    ];
    each.extend([Optic::Distortion(60), Optic::Vertical(40)].map(Adjust::Optic));
    each.extend([Optic::RedFringe(80), Optic::Vignetting(50)].map(Adjust::Optic));
    each.extend(
        [Effect::SoftFocus(60), Effect::Glow(50), Effect::Vignette(-60)].map(Adjust::Effect),
    );
    each.extend([Effect::Tint(Tint::new(30, 50)), Effect::Focal(Some(spot))].map(Adjust::Effect));
    each.push(Adjust::Effect(Effect::Grain(40)));
    let mut recipes: Vec<Develop> =
        each.iter().map(|one| recipe(std::slice::from_ref(one))).collect();
    recipes.push(recipe(&each));
    recipes
}

#[test]
fn a_part_is_the_same_as_that_part_of_the_whole() {
    let photo = scene(1203, 707);
    for recipe in recipes() {
        let drawing = Drawing::new(&photo, &recipe, None);
        let whole: Deep = drawing.whole();
        for (corner, size) in
            [((0, 0), (90, 80)), ((497, 243), (131, 77)), ((901, 500), (999, 999))]
        {
            let part = Part { corner, size }.within(drawing.size());
            let ((x, y), (width, height)) = (part.corner, part.size);
            let cut = imageops::crop_imm(&whole, x, y, width, height).to_image();
            assert!(drawing.part::<u16>(part) == cut, "{part:?} of {recipe:?}");
        }
    }
}

fn ungrained(mut recipe: Develop) -> Develop {
    recipe.effects.grain = 0;
    recipe
}

#[test]
fn a_small_picture_looks_like_the_full_one_made_small() {
    let photo = scene(1000, 640);
    // WHY: grain is laid on the picture as it is drawn, each grain a pixel, whatever its size
    for recipe in recipes().into_iter().map(ungrained) {
        let small = developed(&photo, &recipe, Some(500));
        let full = DynamicImage::ImageRgba8(developed(&photo, &recipe, None));
        let full = crate::scale::fitted(&full, 500).expect("smaller").into_rgba8();
        assert_eq!(small.dimensions(), full.dimensions());
        let (mean, _) = compared(&small, &full);
        assert!(mean < 3.0, "{mean} apart with {recipe:?}");
    }
}
