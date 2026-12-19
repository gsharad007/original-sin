use image::Rgba;
use sin_catalog::develop::{Develop, Finish};

use super::*;

const FLAT: sin_catalog::develop::Levels = [[1; 256]; 3];

/// Any card, software included. Where none is found the test passes
/// without drawing, unless `SIN_REQUIRE_GPU` asks for one, as CI does.
fn card() -> Option<Gpu> {
    let found = Gpu::find(true);
    assert!(
        found.is_some() || std::env::var_os("SIN_REQUIRE_GPU").is_none(),
        "no graphics card or software renderer was found"
    );
    found
}

fn gradient(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let level =
            |v: u32, of: u32| u8::try_from(v * 255 / of.max(2).saturating_sub(1)).unwrap_or(255);
        Rgba([level(x, width), level(y, height), 90, 255])
    })
}

fn developed(gpu: &Gpu, image: &RgbaImage, recipe: &Develop) -> RgbaImage {
    developed_from(gpu, gpu.upload(image), recipe)
}

/// The photo, once on the card, developed by the recipe and read back.
fn developed_from(gpu: &Gpu, photo: Option<Photo>, recipe: &Develop) -> RgbaImage {
    let photo = photo.expect("uploaded");
    let plan = Plan::new(recipe, photo.size(), None, &FLAT).expect("planned");
    gpu.develop(&photo, &plan).expect("developed")
}

#[test]
fn software_renderers_are_known_by_name() {
    assert!(is_software("llvmpipe (LLVM 19.1.7, 256 bits)"));
    assert!(is_software("Microsoft Basic Render Driver"));
    assert!(is_software("SwiftShader Device (Subzero)"));
    assert!(!is_software("AMD Radeon RX 6600 (radeonsi, navi23, LLVM 15.0.7)"));
    assert!(!is_software("NVIDIA GeForce RTX 3060/PCIe/SSE2"));
    assert!(!is_software("Mesa Intel(R) UHD Graphics 620 (KBL GT2)"));
}

/// Every check that draws, one after another on one card.
// WHY: Windows' software renderer crashed when tests running together each opened a card
#[test]
fn the_card_draws_each_check_in_turn() {
    let Some(mut gpu) = card() else { return };
    an_untouched_photo_comes_back_as_it_went(&gpu);
    black_and_white_is_grey_and_brighter_is_brighter(&gpu);
    what_the_card_cannot_take_is_refused(&gpu);
    let deep = gpu.deep;
    deep_photos_keep_their_steps_on_the_card_both_ways(&mut gpu);
    gpu.deep = deep;
    each_photo_goes_up_at_its_depth_and_says_what_it_takes(&mut gpu);
}

fn an_untouched_photo_comes_back_as_it_went(gpu: &Gpu) {
    assert_ne!(gpu.name(), "");
    let image = gradient(37, 23);
    let back = developed(gpu, &image, &Develop::default());
    let most = image.pixels().zip(back.pixels()).map(|(a, b)| difference(*a, *b)).max();
    assert_eq!((back.dimensions(), most), ((37, 23), Some(0)));
}

fn black_and_white_is_grey_and_brighter_is_brighter(gpu: &Gpu) {
    let image = gradient(16, 16);
    let grey =
        developed(gpu, &image, &Develop { finish: Finish::BlackWhite, ..Develop::default() });
    assert!(grey.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
    let lighter = developed(gpu, &image, &Develop { exposure: 50, ..Develop::default() });
    let sum = |picture: &RgbaImage| picture.pixels().map(|p| u32::from(p[1])).sum::<u32>();
    assert!(sum(&lighter) > sum(&image));
}

fn what_the_card_cannot_take_is_refused(gpu: &Gpu) {
    assert!(gpu.upload(&RgbaImage::new(gpu.largest + 1, 1)).is_none());
    assert!(gpu.upload(&RgbaImage::new(0, 0)).is_none());
    let photo = gpu.upload(&gradient(4, 4)).expect("uploaded");
    let mut plan = Plan::new(&Develop::default(), photo.size(), None, &FLAT).expect("plan");
    plan.size = (gpu.largest + 1, 1);
    assert!(gpu.develop(&photo, &plan).is_none());
}

fn difference(a: Rgba<u8>, b: Rgba<u8>) -> u8 {
    a.0.iter().zip(b.0).map(|(x, y)| x.abs_diff(y)).max().unwrap_or(0)
}

/// A dark ramp across 16-bit levels: 256 steps within the bottom eighth,
/// where 8 bits keep only 32 of them.
fn dark_ramp() -> Deep {
    Deep::from_fn(256, 4, |x, _| {
        let level = u16::try_from(x * 32).unwrap_or(u16::MAX);
        Rgba([level, level, level, u16::MAX])
    })
}

/// How many levels the red channel of a picture takes.
fn levels(picture: &RgbaImage) -> usize {
    picture.pixels().map(|p| p[0]).collect::<std::collections::BTreeSet<_>>().len()
}

fn developed_deep(gpu: &Gpu, image: &Deep, recipe: &Develop) -> RgbaImage {
    developed_from(gpu, gpu.upload_deep(image), recipe)
}

fn deep_photos_keep_their_steps_on_the_card_both_ways(gpu: &mut Gpu) {
    let image = dark_ramp();
    let eight = DynamicImage::ImageRgba16(image.clone()).to_rgba8();
    let brighter = Develop { exposure: 100, ..Develop::default() };
    let from_eight = developed(gpu, &eight, &brighter);
    for deep in [gpu.deep, HALF] {
        gpu.deep = deep;
        let untouched = developed_deep(gpu, &image, &Develop::default());
        let most = eight.pixels().zip(untouched.pixels()).map(|(a, b)| difference(*a, *b)).max();
        assert_eq!(most, Some(0), "{deep:?}: untouched, it rounds as the CPU does");
        let from_deep = developed_deep(gpu, &image, &brighter);
        let (fine, coarse) = (levels(&from_deep), levels(&from_eight));
        assert!(fine > coarse + coarse / 2, "{deep:?}: {fine} levels against {coarse}");
    }
}

fn each_photo_goes_up_at_its_depth_and_says_what_it_takes(gpu: &mut Gpu) {
    let shallow = gpu.upload_picture(&DynamicImage::ImageRgb8(image::RgbImage::new(8, 2)));
    assert_eq!(shallow.map(|photo| photo.bytes()), Some(8 * 2 * 4));
    let deep = DynamicImage::ImageRgb16(ImageBuffer::new(8, 2));
    assert_eq!(gpu.upload_picture(&deep).map(|photo| photo.bytes()), Some(8 * 2 * 8));
    gpu.deep = HALF;
    assert_eq!(gpu.upload_picture(&deep).map(|photo| photo.bytes()), Some(8 * 2 * 8));
    assert!(gpu.upload_deep(&Deep::new(0, 0)).is_none());
    assert!(gpu.upload_deep(&Deep::new(gpu.largest + 1, 1)).is_none());
}
