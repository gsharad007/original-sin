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
    let photo = gpu.upload(image).expect("uploaded");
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

#[test]
fn an_untouched_photo_comes_back_as_it_went() {
    let Some(gpu) = card() else { return };
    assert!(!gpu.name().is_empty());
    let image = gradient(37, 23);
    let back = developed(&gpu, &image, &Develop::default());
    let most = image.pixels().zip(back.pixels()).map(|(a, b)| difference(*a, *b)).max();
    assert_eq!((back.dimensions(), most), ((37, 23), Some(0)));
}

#[test]
fn black_and_white_is_grey_and_brighter_is_brighter() {
    let Some(gpu) = card() else { return };
    let image = gradient(16, 16);
    let grey =
        developed(&gpu, &image, &Develop { finish: Finish::BlackWhite, ..Develop::default() });
    assert!(grey.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
    let lighter = developed(&gpu, &image, &Develop { exposure: 50, ..Develop::default() });
    let sum = |picture: &RgbaImage| picture.pixels().map(|p| u32::from(p[1])).sum::<u32>();
    assert!(sum(&lighter) > sum(&image));
}

#[test]
fn what_the_card_cannot_take_is_refused() {
    let Some(gpu) = card() else { return };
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
