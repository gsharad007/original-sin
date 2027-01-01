//! Edits drawn for the screen and copies made for sharing.

use std::fs;

use image::DynamicImage;
use sin_catalog::develop::{Adjust, Curve, Effect, Optic, Part};
use sin_catalog::{Develop, Rotation};
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_imaging::develop::developed;
use sin_imaging::picture::histogram;
use sin_output::export::{Effort, ExportItem, ExportOptions, Format, copy_of};
use sin_output::made::{Origin, Source};
use sin_stitch::collage::{CollageOptions, compose};

use super::samples::{WHOLE, camera_jpeg, scene};
use super::{Bench, Done};

/// The side of the copy the viewer edits, and the one it draws.
const KEPT: (u32, u32) = (3840, 2880);
const DRAWN: u32 = 2560;

fn recipe(adjusts: &[Adjust]) -> Develop {
    let mut develop = Develop::default();
    for adjust in adjusts {
        adjust.apply(&mut develop);
    }
    develop
}

/// Each tool of the editor by itself.
fn tools() -> Vec<(&'static str, Vec<Adjust>)> {
    vec![
        ("tone", vec![Adjust::Exposure(20), Adjust::Contrast(20), Adjust::Shadows(30)]),
        ("curve", vec![Adjust::Curve(Curve::new([[64, 40], [192, 220]])), Adjust::Warmth(20)]),
        ("hues", vec![Adjust::Band(1, Part::Saturation, 40), Adjust::Saturation(20)]),
        ("automatic", vec![Adjust::Lucky]),
        ("sharpen", vec![Adjust::Sharpen(50)]),
        ("straighten", vec![Adjust::Straighten(35)]),
        ("noise", vec![Adjust::Noise(50)]),
        ("clarity", vec![Adjust::Clarity(40)]),
        ("dehaze", vec![Adjust::Dehaze(40)]),
        ("lens", vec![Adjust::Optic(Optic::Distortion(20)), Adjust::Optic(Optic::RedFringe(10))]),
        ("grain", vec![Adjust::Effect(Effect::Grain(30)), Adjust::Effect(Effect::Vignette(-30))]),
        ("glow", vec![Adjust::Effect(Effect::Glow(30)), Adjust::Effect(Effect::SoftFocus(30))]),
    ]
}

pub(super) fn run(bench: &Bench) -> Done {
    drawn(bench)?;
    exported(bench)?;
    made(bench)
}

fn drawn(bench: &Bench) -> Done {
    if !bench.wants_any(&["edit", "histogram"]) {
        return Ok(());
    }
    let picture = DynamicImage::ImageRgb8(scene(KEPT, 9));
    let mut every = Vec::new();
    for (name, adjusts) in tools() {
        let edits = recipe(&adjusts);
        bench.time(&format!("edit {name}"), || developed(&picture, &edits, Some(DRAWN)))?;
        every.extend(adjusts);
    }
    let every = recipe(&every);
    bench.time("edit with every tool", || developed(&picture, &every, Some(DRAWN)))?;
    let untouched = Develop::default();
    let shown = developed(&picture, &untouched, Some(DRAWN));
    bench.time("edit nothing", || developed(&picture, &untouched, Some(DRAWN)))?;
    bench.time("histogram", || histogram(&shown))
}

fn exported(bench: &Bench) -> Done {
    if !bench.wants("export") {
        return Ok(());
    }
    let folder = tempfile::tempdir()?;
    fs::write(folder.path().join("a.jpg"), camera_jpeg(WHOLE, 7))?;
    let item = ExportItem {
        relative: "a.jpg".into(),
        rotation: Rotation::default(),
        develop: recipe(&[Adjust::Exposure(15), Adjust::Sharpen(30)]),
        file_name: "a".to_owned(),
        xmp: None,
    };
    let kinds = [
        ("jpeg", Format::Jpeg { quality: 90 }, Some(2048)),
        ("jpeg, whole", Format::Jpeg { quality: 90 }, None),
        ("png", Format::Png, Some(2048)),
        ("webp", Format::WebP, Some(2048)),
        ("avif", Format::Avif { quality: 80 }, Some(2048)),
        ("tiff", Format::Tiff, Some(2048)),
    ];
    for (kind, format, longest_side) in kinds {
        let options = ExportOptions {
            folder: folder.path().to_path_buf(),
            longest_side,
            format,
            watermark: None,
            effort: Effort::default(),
        };
        bench.time(&format!("export {kind}"), || copy_of(folder.path(), &item, &options))?;
    }
    Ok(())
}

/// Photos made of others: exposures merged, panoramas and collages.
fn made(bench: &Bench) -> Done {
    if !bench.wants_any(&["merge exposures", "stitch a panorama", "collage"]) {
        return Ok(());
    }
    let folder = tempfile::tempdir()?;
    let wide = DynamicImage::ImageRgb8(textured((5200, 1800)));
    let mut sources = Vec::new();
    for (at, left) in [0, 1300, 2600].into_iter().enumerate() {
        let name = format!("{at}.jpg");
        let part = wide.crop_imm(left, 0, 2600, 1800);
        let bytes = sin_imaging::picture::encode_jpeg(&part, 92);
        fs::write(folder.path().join(&name), &bytes)?;
        let content = ContentHash::from_bytes([1; 32]);
        let origin = Origin { relative: name.into(), ..Origin::default() };
        sources.push(Source { content, rotation: Rotation::default(), origin });
    }
    let (cancel, quiet) = (Cancel::default(), |_| {});
    let same: Vec<Source> = sources.first().into_iter().cycle().take(3).cloned().collect();
    bench.time("merge exposures", || {
        sin_stitch::merge::merge(folder.path(), &same, &cancel, &quiet).is_ok()
    })?;
    bench.time("stitch a panorama", || {
        sin_stitch::panorama::stitch(folder.path(), &sources, &cancel, &quiet).is_ok()
    })?;
    let pictures: Vec<_> =
        (0..9).map(|seed| DynamicImage::ImageRgb8(scene((900, 600), seed)).to_rgba8()).collect();
    bench.time("collage", || compose(&pictures, CollageOptions::default()))
}

/// Blots of all sizes, whose corners the stitching can match.
fn textured((width, height): (u32, u32)) -> image::RgbImage {
    let mut chance = super::samples::Chance::new(77);
    let mut picture = scene((width, height), 21);
    for _ in 0..2600 {
        let mut under =
            |most: u32| u32::try_from(chance.under(u64::from(most))).unwrap_or_default();
        let (left, top, side) = (under(width - 70), under(height - 70), 6 + under(60));
        let shade = [under(255), under(255), under(255)].map(|v| u8::try_from(v).unwrap_or(0));
        for (x, y) in (top..top + side).flat_map(|y| (left..left + side).map(move |x| (x, y))) {
            picture.put_pixel(x, y, image::Rgb(shade));
        }
    }
    picture
}
