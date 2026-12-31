use image::{RgbaImage, imageops};
use rayon::prelude::*;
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

mod kept;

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
    let photo = scene(643, 377);
    recipes().par_iter().for_each(|recipe| {
        let drawing = Drawing::new(&photo, recipe, None);
        let whole: Deep = drawing.whole();
        for (corner, size) in [((0, 0), (90, 80)), ((237, 243), (61, 37)), ((501, 300), (999, 999))]
        {
            let part = Part { corner, size }.within(drawing.size());
            let ((x, y), (width, height)) = (part.corner, part.size);
            let cut = imageops::crop_imm(&whole, x, y, width, height).to_image();
            assert!(drawing.part::<u16>(part) == cut, "{part:?} of {recipe:?}");
        }
    });
}

#[test]
fn only_what_is_asked_for_is_worked() {
    let small = measured(&scene(64, 48), &Develop::default());
    assert!(tools(&Develop::default(), 1.0, Some(small)).is_empty());
    assert!(!measures(&recipe(&[Adjust::Exposure(20), Adjust::Noise(20)])));
    let brighter = recipe(&[Adjust::Exposure(20)]);
    let margins: Vec<u32> = tools(&brighter, 1.0, None).iter().map(|tool| tool.margin()).collect();
    assert_eq!(margins, [0], "each pixel by itself needs none round it");
    let measuring = [Adjust::AutoContrast(true), Adjust::AutoColour(true)].into_iter().chain([
        Adjust::Dehaze(-1),
        Adjust::Clarity(1),
        Adjust::Effect(Effect::SoftFocus(1)),
        Adjust::Effect(Effect::Glow(1)),
    ]);
    for one in measuring.map(|one| recipe(&[one])) {
        assert!(measures(&one), "{one:?}");
    }
}

#[test]
fn what_was_put_right_is_measured_as_it_is() {
    let spot = Spot::new(0.5, 0.5, 0.4).expect("spot");
    let red = DynamicImage::from(RgbaImage::from_fn(64, 64, |x, _| {
        Rgba([200, 20, u8::from(x > 20), 255])
    }));
    let put_right =
        Develop { red_eye: vec![spot], patches: vec![Patch::heal(spot)], ..Develop::default() };
    let levels = |recipe| measured(&red, recipe).rgb;
    assert!(levels(&put_right) == levels(&Develop::default()), "not put right once more");
}

fn ungrained(mut recipe: Develop) -> Develop {
    recipe.effects.grain = 0;
    recipe
}

#[test]
fn a_small_picture_looks_like_the_full_one_made_small() {
    let photo = scene(600, 384);
    // WHY: grain is laid on the picture as it is drawn, each grain a pixel, whatever its size
    recipes().into_par_iter().map(ungrained).for_each(|recipe| {
        let small = developed(&photo, &recipe, Some(300));
        let full = DynamicImage::ImageRgba8(developed(&photo, &recipe, None));
        let full = crate::scale::fitted(&full, 300).expect("smaller").into_rgba8();
        assert_eq!(small.dimensions(), full.dimensions());
        let (mean, _) = compared(&small, &full);
        assert!(mean < 3.0, "{mean} apart with {recipe:?}");
    });
}
