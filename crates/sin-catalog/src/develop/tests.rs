use super::*;
use crate::develop::written::{NAMES, properties, take};

/// Whether two points are the same, but for rounding.
pub(super) fn close((ax, ay): (f64, f64), (bx, by): (f64, f64)) -> bool {
    (ax - bx).abs() < 1e-6 && (ay - by).abs() < 1e-6
}

/// Levels with blue only in a narrow band, as under a colour cast.
fn blue_cast() -> Levels {
    let mut cast = flat();
    cast[2] = [0; 256];
    cast[2][100..=120].fill(10);
    cast
}

fn flat() -> Levels {
    let mut levels = [[0; 256]; 3];
    for channel in &mut levels {
        for count in &mut channel[64..=192] {
            *count = 10;
        }
    }
    levels
}

#[test]
fn an_untouched_recipe_changes_nothing() {
    let develop = Develop::default();
    assert!(develop.is_untouched() && develop.tone_is_untouched());
    let tables = develop.tables(&flat());
    assert!(tables.iter().all(|t| t.iter().enumerate().all(|(l, &v)| usize::from(v) == l)));
    assert!(develop.grade().is_neutral());
    assert_eq!(develop.grade().apply([10, 120, 250]), [10, 120, 250]);
    assert_eq!(develop.shape(400.0, 300.0), (400.0, 300.0));
}

#[test]
fn automatic_contrast_stretches_to_the_full_range() {
    let develop = Develop { auto_contrast: true, ..Develop::default() };
    let tables = develop.tables(&flat());
    assert!(tables[0][64] < 5 && tables[0][192] > 250);
    assert!(tables[0][100] < tables[0][150]);
    let colour = Develop { auto_colour: true, ..Develop::default() };
    let tables = colour.tables(&blue_cast());
    assert!(tables[2][120] > 250 && tables[0][120] < 200);
}

#[test]
fn sliders_move_tones_the_expected_way() {
    let bright = Develop { exposure: 50, ..Develop::default() }.tables(&flat());
    let dark = Develop { exposure: -50, ..Develop::default() }.tables(&flat());
    assert!(bright[1][100] > 100 && dark[1][100] < 100);
    let punchy = Develop { contrast: 50, ..Develop::default() }.tables(&flat());
    assert!(punchy[0][60] < 60 && punchy[0][200] > 200);
    let lifted = Develop { shadows: 100, ..Develop::default() }.tables(&flat());
    assert!(lifted[0][60] > 60 && lifted[0][255] == 255);
    let levels = Develop { black: 20, white: 200, ..Develop::default() }.tables(&flat());
    assert!(levels[0][20] == 0 && levels[0][200] == 255);
    for adjusted in [&bright, &dark, &punchy, &lifted] {
        assert!(adjusted[0].windows(2).all(|w| w[0] <= w[1]), "tables never fold over");
    }
}

#[test]
fn grades_change_colour() {
    let warm = Develop { warmth: 50, ..Develop::default() }.grade().apply([100, 100, 100]);
    assert!(warm[0] > 100 && warm[2] < 100);
    let grey = Develop { saturation: -100, ..Develop::default() }.grade().apply([200, 50, 50]);
    assert!(grey[0] == grey[1] && grey[1] == grey[2]);
    let bw = Develop { finish: Finish::BlackWhite, ..Develop::default() };
    assert_eq!(bw.grade().apply([255, 255, 255]), [255; 3]);
    let sepia = Develop { finish: Finish::Sepia, ..Develop::default() }.grade().apply([128; 3]);
    assert!(sepia[0] > sepia[1] && sepia[1] > sepia[2]);
}

#[test]
fn fine_tables_agree_with_the_byte_tables_and_keep_levels_apart() {
    let curve = Curve::new([[64, 40], [192, 220]]);
    let develop = Develop { exposure: 30, contrast: 40, shadows: 50, curve, ..Develop::default() };
    let (bytes, fine) = (develop.level_tables(&flat()), develop.fine_tables(&flat()));
    assert!(fine.iter().all(|table| table.len() == 4097) && fine[0] == fine[2]);
    for (level, byte) in bytes[1].iter().enumerate() {
        let (at, past) =
            (level * 4096 / 255, f32::from(u16::try_from(level * 4096 % 255).expect("small")));
        let next = fine[1][(at + 1).min(4096)];
        let read = (next - fine[1][at]).mul_add(past / 255.0, fine[1][at]);
        assert!((read - byte).abs() < 0.05, "{level}: {read}, not {byte}");
    }
    assert!(fine[0].windows(2).all(|pair| pair[0] <= pair[1]), "tables never fold over");
    assert!(fine[0][1600..1730].windows(2).all(|pair| pair[0] < pair[1]), "middle levels apart");
    let colour = Develop { auto_colour: true, ..Develop::default() };
    let fine = colour.fine_tables(&blue_cast());
    assert!(fine[2][1928] > 249.0 && fine[0][1928] < 202.0, "each channel its own");
}

#[test]
fn a_grade_weighs_each_colour_against_the_brightness_of_all() {
    let near = |found: [f32; 3], expected: [f32; 3]| {
        let is_near = found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01);
        assert!(is_near, "{found:?}, not {expected:?}");
    };
    // WHY: the brightness of this one is 82.05, by the weights of BT.601
    let rgb = [100.0, 50.0, 200.0];
    let sepia = Develop { finish: Finish::Sepia, ..Develop::default() }.grade().mix();
    near(sepia.apply(rgb), [95.7935, 79.9475, 62.358]);
    let half = Develop { saturation: -50, ..Develop::default() }.grade().mix();
    near(half.apply(rgb), [91.025, 66.025, 141.025]);
}

#[test]
fn grades_keep_the_fractions_of_deep_levels() {
    let grade = Develop { warmth: 40, saturation: 30, ..Develop::default() }.grade();
    let whole = grade.mix().apply([100.0, 61.0, 31.0]).map(|l| l.clamp(0.0, 255.0).round());
    assert_eq!(whole, grade.apply([100, 61, 31]).map(f32::from));
    let finer = grade.mix().apply([100.25, 61.0, 31.0]);
    assert!(finer[0] > grade.mix().apply([100.0, 61.0, 31.0])[0], "fractions are kept");
}

#[test]
fn crops_and_spots_stay_inside_the_picture() {
    assert!(Crop::new(0.1, 0.1, 0.9, 0.8).is_some());
    assert!(Crop::new(0.5, 0.1, 0.4, 0.8).is_none());
    assert!(Crop::new(0.0, 0.0, 1.2, 1.0).is_none());
    assert!(Crop::new(0.5, 0.5, 0.505, 0.9).is_none());
    assert!(Spot::new(0.5, 0.5, 0.0).is_none() && Spot::new(0.5, 0.5, 0.02).is_some());
    let crop = Crop::new(0.25, 0.0, 0.75, 0.5).expect("crop");
    let develop = Develop { crop: Some(crop), ..Develop::default() };
    assert_eq!(develop.shape(400.0, 200.0), (200.0, 100.0));
    let (x, y) = develop.source_point((0.5, 0.5), (400.0, 200.0));
    assert!((x - 0.5).abs() < 1e-9 && (y - 0.25).abs() < 1e-9);
    let mapping = develop.mapping(400.0, 200.0);
    assert!((mapping.zoom() - 1.0).abs() < 1e-9);
    let edges = mapping.crop();
    assert!(edges.iter().zip([0.25, 0.0, 0.75, 0.5]).all(|(a, b)| (a - b).abs() < 1e-9));
    assert_eq!(mapping.source((0.0, 0.0)), (100.0, 0.0));
}

#[test]
fn camera_points_find_their_place_on_the_developed_picture() {
    let develop =
        Develop { crop: Crop::new(0.1, 0.2, 0.7, 0.9), straighten: 55, ..Develop::default() };
    let camera = develop.camera_shape(240.0, 280.0);
    assert!((camera.0 - 400.0).abs() < 1e-6 && (camera.1 - 400.0).abs() < 1e-6);
    for point in [(0.0, 0.0), (0.5, 0.5), (0.9, 0.2), (1.2, -0.1)] {
        let (x, y) = develop.source_point(point, camera);
        let back = develop.place_point((x, y), camera);
        assert!((back.0 - point.0).abs() < 1e-9 && (back.1 - point.1).abs() < 1e-9);
    }
    let flat = Develop::default();
    assert_eq!(flat.place_point((0.25, 0.75), (0.0, 0.0)), (0.0, 0.0));
}

#[test]
fn straightening_turns_about_the_centre_and_fills_the_frame() {
    let level = Straighten::new(0.0, 400.0, 300.0);
    assert!(level.is_level());
    assert_eq!(level.source(10.0, 20.0), (10.0, 20.0));
    let turned = Straighten::new(10.0, 400.0, 300.0);
    let centre = turned.source(200.0, 150.0);
    assert!((centre.0 - 200.0).abs() < 1e-9 && (centre.1 - 150.0).abs() < 1e-9);
    for corner in [(0.0, 0.0), (400.0, 0.0), (0.0, 300.0), (400.0, 300.0)] {
        let (x, y) = turned.source(corner.0, corner.1);
        assert!((-1e-6..=400.000_001).contains(&x) && (-1e-6..=300.000_001).contains(&y));
    }
}

#[test]
fn adjustments_clamp_and_replace() {
    let mut develop = Develop::default();
    for adjust in [
        Adjust::Straighten(900),
        Adjust::Exposure(120),
        Adjust::Sharpen(250),
        Adjust::Levels(200, 100),
        Adjust::Lucky,
        Adjust::AddRedEye(Spot::new(0.4, 0.4, 0.02).expect("spot")),
    ] {
        adjust.apply(&mut develop);
    }
    assert_eq!((develop.straighten, develop.exposure, develop.sharpen), (450, 100, 100));
    assert_eq!((develop.black, develop.white, develop.red_eye.len()), (0, 255, 1));
    assert!(develop.auto_contrast && develop.auto_colour);
    assert!(develop.uncropped().crop.is_none());
    Adjust::ClearRedEye.apply(&mut develop);
    Adjust::All(Develop::default()).apply(&mut develop);
    assert!(develop.is_untouched());
}

fn toned() -> Develop {
    Develop {
        crop: Crop::new(0.1, 0.2, 0.9, 0.8),
        straighten: -25,
        red_eye: vec![Spot::new(0.3, 0.4, 0.02).expect("spot")],
        patches: vec![Patch::heal(Spot::new(0.6, 0.6, 0.01).expect("spot"))],
        auto_contrast: true,
        auto_colour: true,
        exposure: 10,
        contrast: -20,
        shadows: 30,
        midtones: -40,
        highlights: 50,
        saturation: -60,
        warmth: 70,
        black: 5,
        white: 250,
        sharpen: 40,
        ..Develop::default()
    }
}

pub(crate) fn everything() -> Develop {
    let effects = Effects {
        vignette: -35,
        grain: 20,
        glow: 30,
        soft_focus: 40,
        tint: Tint::new(200, 60),
        filter: Some(30),
        focal: Spot::new(0.4, 0.5, 0.25),
    };
    let curve = Curve::new([[0, 12], [70, 50], [190, 210]]);
    let spot = Spot::new(0.5, 0.5, 0.3).expect("spot");
    let local = vec![Local::new(Area::Radial { spot, outside: true })];
    Develop { curve, local, effects, finish: Finish::Sepia, ..tooled() }
}

/// A recipe with every tool of the detail, colour-by-hue and lens kinds.
fn tooled() -> Develop {
    let mut bands = Bands::default();
    bands.set(2, Part::Hue, -40);
    bands.set(5, Part::Lightness, 25);
    let profile = Profile::read("ptlens 0.01 -0.02 0.03;linear 1.001 0.999;pa -0.3 0.1 0;1 1.5")
        .map(Box::new);
    let optics =
        Optics { distortion: 20, vertical: -35, red_fringe: 5, profile, ..Optics::default() };
    let neutral = Some(Neutral::new(1250, 830));
    Develop { neutral, bands, noise: 35, clarity: -20, dehaze: 45, optics, ..toned() }
}

#[test]
fn the_new_tools_are_drawn_by_the_cpu_and_white_balance_by_the_tables() {
    let tools = [
        Adjust::Band(3, Part::Saturation, 20),
        Adjust::Noise(30),
        Adjust::Clarity(-10),
        Adjust::Dehaze(40),
        Adjust::Optic(Optic::Vignetting(30)),
    ];
    for tool in tools {
        let mut develop = Develop::default();
        tool.apply(&mut develop);
        assert!(develop.needs_the_cpu() && !develop.is_untouched(), "{tool:?}");
    }
    let detailed = Develop { noise: 50, clarity: 30, ..Develop::default() };
    assert!(detailed.tone_is_untouched(), "detail is not tone");
    let mut clamped = Develop::default();
    for adjust in [Adjust::Noise(200), Adjust::Clarity(-128), Adjust::Dehaze(127)] {
        adjust.apply(&mut clamped);
    }
    assert_eq!((clamped.noise, clamped.clarity, clamped.dehaze), (100, -100, 100));
}

#[test]
fn a_picked_white_balance_goes_into_each_channels_table() {
    let mut balanced = Develop::default();
    Adjust::Neutral(Neutral::picked([200.0, 150.0, 100.0])).apply(&mut balanced);
    assert!(!balanced.needs_the_cpu() && !balanced.tone_is_untouched());
    let tables = balanced.tables(&flat());
    assert!(tables[0][150] < 150 && tables[2][150] > 150, "red down, blue up");
    let fine = balanced.fine_tables(&flat());
    assert!(fine[0][2400] < fine[1][2400] && fine[2][2400] > fine[1][2400]);
    Adjust::Neutral(None).apply(&mut balanced);
    assert!(balanced.is_untouched());
}

#[test]
fn corrections_bend_the_mapping_both_ways() {
    let optics = Optics { distortion: -60, vertical: 40, ..Optics::default() };
    let develop = Develop {
        optics,
        straighten: 30,
        crop: Crop::new(0.1, 0.1, 0.9, 0.8),
        ..Develop::default()
    };
    let mapping = develop.mapping(600.0, 400.0);
    assert_eq!(develop.cropped((600, 400)), None);
    assert!(mapping.zoom() > 1.0);
    for point in [(0.0, 0.0), (0.5, 0.5), (0.8, 0.1), (1.0, 1.0)] {
        let back = mapping.place(mapping.source(point));
        assert!((back.0 - point.0).abs() < 1e-6 && (back.1 - point.1).abs() < 1e-6, "{point:?}");
    }
    assert_eq!(Develop::default().cropped((10, 9)), Some(((0, 0), (10, 9))));
}

#[test]
fn recipes_round_trip_through_their_properties() {
    let develop = everything();
    let mut read = Develop::default();
    for (name, value) in properties(&develop) {
        assert!(take(&mut read, name.trim_start_matches("sin:"), &value), "{name}");
    }
    assert_eq!(read, develop);
    assert!(!take(&mut read, "Favorite", "True"));
    assert_eq!(properties(&Develop::default()), Vec::<(&str, String)>::new());
    let written = properties(&develop);
    assert!(written.iter().all(|(name, _)| NAMES.contains(&name.trim_start_matches("sin:"))));
    assert_eq!(written.len(), NAMES.len());
}

#[test]
fn odd_effect_properties_are_read_safely() {
    let mut read = Develop::default();
    for (name, value) in [
        ("Vignette", "x"),
        ("Grain", "500"),
        ("Tint", "20"),
        ("Tint", "NaN,50"),
        ("Filter", "-5"),
        ("Focal", "0.5,0.5"),
        ("Curve", "10,20;x;300,1;40"),
    ] {
        assert!(take(&mut read, name, value), "{name}");
    }
    let effects = read.effects;
    assert_eq!((effects.vignette, effects.grain, effects.tint), (0, 100, None));
    assert_eq!((effects.filter, effects.focal), (None, None));
    assert_eq!(read.curve.points(), [[10, 20]]);
}

#[test]
fn odd_tool_properties_are_read_safely() {
    let mut read = Develop::default();
    for (name, value) in [
        ("Neutral", "5000"),
        ("Bands", "1,2,3;x;400,-400,0"),
        ("Optics", "1,2,3"),
        ("Noise", "300"),
        ("Dehaze", "-250"),
    ] {
        assert!(take(&mut read, name, value), "{name}");
    }
    assert_eq!(read.neutral, None);
    assert_eq!((read.bands.hue[0], read.bands.lightness[0], read.bands.hue[1]), (1, 3, 0));
    assert_eq!((read.bands.hue[2], read.bands.saturation[2]), (100, -100));
    assert!(read.optics.is_none());
    assert_eq!((read.noise, read.dehaze), (100, -100));
    assert!(take(&mut read, "Neutral", "9999,-4"));
    assert_eq!(read.neutral.map(Neutral::parts), Some((4000, 250)));
}

#[test]
fn the_curve_shapes_the_tables_and_effects_need_the_cpu() {
    let lifted = Develop { curve: Curve::new([[128, 170]]), ..Develop::default() };
    let tables = lifted.tables(&flat());
    assert!(tables[0][128] == 170 && tables[1][0] == 0 && tables[2][255] == 255);
    assert!(!lifted.tone_is_untouched() && !lifted.needs_the_cpu());
    let effects = Effects { grain: 10, ..Effects::default() };
    let grainy = Develop { effects, ..Develop::default() };
    assert!(grainy.tone_is_untouched() && grainy.needs_the_cpu());
    let red_eye =
        Develop { red_eye: vec![Spot::new(0.5, 0.5, 0.1).expect("spot")], ..Develop::default() };
    assert!(red_eye.needs_the_cpu());
    let mut changed = Develop::default();
    Adjust::Curve(Curve::new([[60, 30]])).apply(&mut changed);
    Adjust::Effect(Effect::Glow(40)).apply(&mut changed);
    assert_eq!((changed.curve.points().len(), changed.effects.glow), (1, 40));
}

#[test]
fn circles_on_the_camera_picture_land_on_the_developed_one() {
    let spot = Spot::new(0.5, 0.25, 0.1).expect("spot");
    let flat = Develop::default();
    let [x, y, radius] = flat.placed_circle(spot, (400.0, 200.0));
    assert!((x - 200.0).abs() < 1e-9 && (y - 50.0).abs() < 1e-9 && (radius - 20.0).abs() < 1e-9);
    let cropped = Develop { crop: Crop::new(0.5, 0.0, 1.0, 0.5), ..Develop::default() };
    let [x, y, radius] = cropped.placed_circle(spot, (200.0, 100.0));
    assert!((x - 0.0).abs() < 1e-9 && (y - 50.0).abs() < 1e-9 && (radius - 20.0).abs() < 1e-9);
}

#[test]
fn patches_are_added_undone_and_need_the_cpu() {
    let spot = Spot::new(0.5, 0.5, 0.02).expect("spot");
    let mut develop = Develop::default();
    Adjust::AddPatch(Patch::heal(spot)).apply(&mut develop);
    Adjust::AddPatch(Patch::copy(spot, Point::new(0.6, 0.5).expect("point"))).apply(&mut develop);
    assert!(develop.needs_the_cpu() && develop.tone_is_untouched());
    Adjust::UndoPatch.apply(&mut develop);
    assert_eq!(develop.patches, [Patch::heal(spot)]);
    Adjust::ClearPatches.apply(&mut develop);
    assert!(develop.is_untouched());
}

#[test]
fn local_adjustments_are_added_changed_and_removed() {
    let spot = Spot::new(0.5, 0.5, 0.3).expect("spot");
    let fresh = Local::new(Area::Radial { spot, outside: false });
    let mut develop = Develop::default();
    Adjust::AddLocal(Local { exposure: -128, ..fresh }).apply(&mut develop);
    assert_eq!(develop.local[0].exposure, -100);
    assert!(develop.needs_the_cpu() && develop.tone_is_untouched());
    Adjust::SetLocal(0, Local { warmth: 30, ..fresh }).apply(&mut develop);
    Adjust::SetLocal(5, fresh).apply(&mut develop);
    assert_eq!((develop.local.len(), develop.local[0].warmth), (1, 30));
    Adjust::RemoveLocal(3).apply(&mut develop);
    Adjust::RemoveLocal(0).apply(&mut develop);
    assert!(develop.is_untouched());
}

#[test]
fn colour_bands_are_cleared_together() {
    let mut develop = Develop::default();
    Adjust::Band(3, Part::Saturation, 40).apply(&mut develop);
    Adjust::Band(9, Part::Hue, 40).apply(&mut develop);
    assert_eq!(develop.bands.get(3, Part::Saturation), 40);
    Adjust::ClearBands.apply(&mut develop);
    assert!(develop.is_untouched());
}

#[test]
fn only_what_moves_the_photos_points_changes_its_shape() {
    let plain = Develop::default();
    let corrected = |change: fn(&mut optics::Optics)| {
        let mut optics = optics::Optics::default();
        change(&mut optics);
        Develop { optics, ..Develop::default() }
    };
    let alike = [
        Develop { exposure: 9, noise: 40, sharpen: 20, ..Develop::default() },
        corrected(|optics| optics.red_fringe = 9),
        corrected(|optics| optics.vignetting = 9),
    ];
    assert!(alike.iter().all(|other| other.is_shaped_as(&plain)));
    let shaped = [
        Develop { crop: Crop::new(0.0, 0.0, 0.5, 1.0), ..Develop::default() },
        Develop { straighten: 9, ..Develop::default() },
        corrected(|optics| optics.distortion = 9),
        corrected(|optics| optics.vertical = 9),
        corrected(|optics| optics.horizontal = 9),
        corrected(|optics| optics.profile = profile::Profile::read("-;-;-;1 1.5").map(Box::new)),
    ];
    assert!(shaped.iter().all(|other| !other.is_shaped_as(&plain)));
}

#[test]
fn a_crop_alone_keeps_whole_pixels_inside_the_picture() {
    let cropped = |crop: [f64; 4], camera| {
        let [left, top, right, bottom] = crop;
        let develop = Develop { crop: Crop::new(left, top, right, bottom), ..Develop::default() };
        develop.cropped(camera)
    };
    let middle = cropped([0.25, 0.1, 0.75, 0.9], (4000, 3000));
    assert_eq!(middle, Some(((1000, 300), (2000, 2400))));
    let end = cropped([0.5, 0.5, 1.0, 1.0], (101, 203));
    assert_eq!(end, Some(((51, 102), (50, 101))), "rounded, but not past the last pixel");
    let start = cropped([0.0, 0.0, 0.5, 1.0], (4000, 3000));
    assert_eq!(start, Some(((0, 0), (2000, 3000))));
    let turned = Develop { straighten: 9, ..Develop::default() };
    assert_eq!(turned.cropped((4000, 3000)), None);
}
