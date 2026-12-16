//! How a recipe is written to XMP and read back, as `sin:` properties.

use super::{
    Adjust, Bands, Crop, Curve, Develop, Effect, Effects, Finish, Local, MOST_TILT, Neutral,
    Optics, Patch, Profile, Spot, Tint, levels,
};
use sin_cast::SaturatingFrom;

/// The `sin:` properties a recipe is written as.
pub(crate) const NAMES: [&str; 32] = [
    "Crop",
    "Straighten",
    "RedEye",
    "Patches",
    "AutoContrast",
    "AutoColour",
    "Exposure",
    "Contrast",
    "Shadows",
    "Midtones",
    "Highlights",
    "Saturation",
    "Warmth",
    "Levels",
    "Sharpen",
    "Finish",
    "Curve",
    "Local",
    "Vignette",
    "Grain",
    "Glow",
    "SoftFocus",
    "Tint",
    "Filter",
    "Focal",
    "Neutral",
    "Bands",
    "Noise",
    "Clarity",
    "Dehaze",
    "Optics",
    "LensProfile",
];

type Property = Option<(&'static str, String)>;

/// How a recipe is written to XMP, as `sin:` properties.
pub(crate) fn properties(develop: &Develop) -> Vec<(&'static str, String)> {
    let tone = tone_properties(develop).into_iter().chain(effect_properties(develop));
    let tone = tone.chain(detail_properties(develop));
    geometry_properties(develop).into_iter().chain(tone).flatten().collect()
}

fn detail_properties(develop: &Develop) -> [Property; 7] {
    let number = |name: &'static str, value: i8| (value != 0).then(|| (name, value.to_string()));
    let [optics, profile] = optic_properties(&develop.optics);
    [
        develop.neutral.map(|neutral| {
            let (red, blue) = neutral.parts();
            ("sin:Neutral", format!("{red},{blue}"))
        }),
        (!develop.bands.is_none()).then(|| ("sin:Bands", bands(&develop.bands))),
        (develop.noise > 0).then(|| ("sin:Noise", develop.noise.to_string())),
        number("sin:Clarity", develop.clarity),
        number("sin:Dehaze", develop.dehaze),
        optics,
        profile,
    ]
}

/// The lens corrections set by hand, then the lens's profile.
fn optic_properties(optics: &Optics) -> [Property; 2] {
    let Optics {
        distortion,
        vertical,
        horizontal,
        vignetting,
        red_fringe,
        blue_fringe,
        ref profile,
    } = *optics;
    let set = [distortion, vertical, horizontal, vignetting, red_fringe, blue_fringe];
    [
        set.iter().any(|&v| v != 0).then(|| ("sin:Optics", joined(&set, ","))),
        profile.as_ref().map(|profile| ("sin:LensProfile", profile.written())),
    ]
}

fn joined(values: &[i8], between: &str) -> String {
    values.iter().map(ToString::to_string).collect::<Vec<_>>().join(between)
}

/// Each band's hue, saturation and lightness, band after band.
fn bands(bands: &Bands) -> String {
    let each = bands.hue.iter().zip(&bands.saturation).zip(&bands.lightness);
    each.map(|((&hue, &saturation), &lightness)| joined(&[hue, saturation, lightness], ","))
        .collect::<Vec<_>>()
        .join(";")
}

fn fractions(spot: Spot) -> String {
    spot.parts().map(|p| format!("{p:.4}")).join(",")
}

fn geometry_properties(develop: &Develop) -> [Property; 5] {
    let spots: Vec<String> = develop.red_eye.iter().copied().map(fractions).collect();
    [
        develop.crop.map(|c| ("sin:Crop", c.edges().map(|e| format!("{e:.4}")).join(","))),
        (develop.straighten != 0)
            .then(|| ("sin:Straighten", format!("{:.1}", develop.tilt_degrees()))),
        (!spots.is_empty()).then(|| ("sin:RedEye", spots.join(";"))),
        (!develop.patches.is_empty()).then(|| ("sin:Patches", patches(develop))),
        (develop.sharpen > 0).then(|| ("sin:Sharpen", develop.sharpen.to_string())),
    ]
}

fn tone_properties(develop: &Develop) -> [Property; 11] {
    let number = |name: &'static str, value: i8| (value != 0).then(|| (name, value.to_string()));
    let on = |name: &'static str, value: bool| value.then(|| (name, "True".to_owned()));
    [
        on("sin:AutoContrast", develop.auto_contrast),
        on("sin:AutoColour", develop.auto_colour),
        number("sin:Exposure", develop.exposure),
        number("sin:Contrast", develop.contrast),
        number("sin:Shadows", develop.shadows),
        number("sin:Midtones", develop.midtones),
        number("sin:Highlights", develop.highlights),
        number("sin:Saturation", develop.saturation),
        number("sin:Warmth", develop.warmth),
        (develop.black, develop.white)
            .ne(&(0, 255))
            .then(|| ("sin:Levels", format!("{},{}", develop.black, develop.white))),
        (develop.finish != Finish::Colour)
            .then(|| ("sin:Finish", develop.finish.code().to_owned())),
    ]
}

fn locals(develop: &Develop) -> String {
    develop.local.iter().map(|local| local.written()).collect::<Vec<_>>().join(";")
}

fn patches(develop: &Develop) -> String {
    develop.patches.iter().map(|patch| patch.written()).collect::<Vec<_>>().join(";")
}

fn effect_properties(develop: &Develop) -> [Property; 9] {
    let Effects { vignette, grain, glow, soft_focus, tint, filter, focal } = develop.effects;
    let amount = |name: &'static str, value: u8| (value > 0).then(|| (name, value.to_string()));
    let points = develop.curve.points().iter().map(|[i, o]| format!("{i},{o}"));
    let points: Vec<String> = points.collect();
    [
        (!points.is_empty()).then(|| ("sin:Curve", points.join(";"))),
        (!develop.local.is_empty()).then(|| ("sin:Local", locals(develop))),
        (vignette != 0).then(|| ("sin:Vignette", vignette.to_string())),
        amount("sin:Grain", grain),
        amount("sin:Glow", glow),
        amount("sin:SoftFocus", soft_focus),
        tint.map(|t| ("sin:Tint", format!("{},{}", t.hue(), t.strength()))),
        filter.map(|hue| ("sin:Filter", hue.to_string())),
        focal.map(|spot| ("sin:Focal", fractions(spot))),
    ]
}

fn numbers(text: &str) -> Vec<f64> {
    text.split(',').filter_map(|part| part.trim().parse().ok()).collect()
}

/// Reads one `sin:` property of a recipe; false when it is not one.
pub(crate) fn take(develop: &mut Develop, local: &str, text: &str) -> bool {
    if let Some(taken) = lists(develop, local, text) {
        return taken;
    }
    let whole = text.trim().parse::<i16>().ok();
    let adjust = match local {
        "Crop" => Adjust::Crop(crop_of(text)),
        "Straighten" => Adjust::Straighten(tilt_of(text)),
        "AutoContrast" => Adjust::AutoContrast(is_true(text)),
        "AutoColour" => Adjust::AutoColour(is_true(text)),
        "Sharpen" => Adjust::Sharpen(whole.and_then(|v| u8::try_from(v).ok()).unwrap_or(0)),
        "Finish" => Adjust::Finish(finish_of(text)),
        _ => match slider_of(local, whole.unwrap_or(0).clamp(-100, 100))
            .or_else(|| effect_of(local, text, whole))
        {
            Some(adjust) => adjust,
            None => return false,
        },
    };
    adjust.apply(develop);
    true
}

/// The properties that hold lists or pairs, read straight into the recipe.
fn lists(develop: &mut Develop, local: &str, text: &str) -> Option<bool> {
    let parts = text.split(';');
    match local {
        "RedEye" => develop.red_eye.extend(parts.filter_map(spot_of)),
        "Patches" => develop.patches.extend(parts.filter_map(Patch::read)),
        "Local" => develop.local.extend(parts.filter_map(Local::read)),
        "Levels" => return Some(levels_of(develop, text)),
        "Bands" => develop.bands = bands_of(text),
        "Neutral" => develop.neutral = neutral_of(text),
        "Optics" => {
            let profile = develop.optics.profile.take();
            develop.optics = Optics { profile, ..optics_of(text) };
        }
        "LensProfile" => develop.optics.profile = Profile::read(text).map(Box::new),
        _ => return None,
    }
    Some(true)
}

fn is_true(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case("true")
}

fn slider_of(local: &str, amount: i16) -> Option<Adjust> {
    let amount = i8::try_from(amount).unwrap_or(0);
    let adjust = match local {
        "Exposure" => Adjust::Exposure,
        "Contrast" => Adjust::Contrast,
        "Shadows" => Adjust::Shadows,
        "Midtones" => Adjust::Midtones,
        "Highlights" => Adjust::Highlights,
        "Saturation" => Adjust::Saturation,
        "Warmth" => Adjust::Warmth,
        "Clarity" => Adjust::Clarity,
        "Dehaze" => Adjust::Dehaze,
        _ => return None,
    };
    Some(adjust(amount))
}

/// The curve or an effect, as a change to the recipe.
fn effect_of(local: &str, text: &str, whole: Option<i16>) -> Option<Adjust> {
    match local {
        "Curve" => Some(Adjust::Curve(curve_of(text))),
        "Noise" => Some(Adjust::Noise(amount_of(whole))),
        _ => effect_named(local, text, whole).map(Adjust::Effect),
    }
}

/// A strength from 0 to 100, none written being none at all.
fn amount_of(whole: Option<i16>) -> u8 {
    whole.and_then(|v| u8::try_from(v.clamp(0, 100)).ok()).unwrap_or(0)
}

/// The effect a key names, read from its whole number or its text.
fn effect_named(local: &str, text: &str, whole: Option<i16>) -> Option<Effect> {
    let amount = amount_of(whole);
    Some(match local {
        "Vignette" => Effect::Vignette(i8::try_from(whole.unwrap_or(0).clamp(-100, 100)).ok()?),
        "Grain" => Effect::Grain(amount),
        "Glow" => Effect::Glow(amount),
        "SoftFocus" => Effect::SoftFocus(amount),
        "Tint" => Effect::Tint(tint_of(text)),
        "Filter" => Effect::Filter(whole.and_then(|v| u16::try_from(v).ok())),
        "Focal" => Effect::Focal(spot_of(text)),
        _ => return None,
    })
}

fn neutral_of(text: &str) -> Option<Neutral> {
    let [red, blue] = numbers(text)[..] else { return None };
    Some(Neutral::new(gain(red)?, gain(blue)?))
}

/// A gain in thousandths, as a whole number no bigger than a u16 holds.
fn gain(value: f64) -> Option<u16> {
    value.is_finite().then(|| u16::saturating_from(value.round().clamp(0.0, f64::from(u16::MAX))))
}

/// Up to eight bands of three numbers each; what is missing or broken
/// stays untouched.
fn bands_of(text: &str) -> Bands {
    let mut bands = Bands::default();
    let slots =
        bands.hue.iter_mut().zip(bands.saturation.iter_mut()).zip(bands.lightness.iter_mut());
    for (((hue, saturation), lightness), band) in slots.zip(text.split(';')) {
        if let [h, s, l] = small_numbers(band)[..] {
            (*hue, *saturation, *lightness) = (h, s, l);
        }
    }
    bands
}

fn optics_of(text: &str) -> Optics {
    let [distortion, vertical, horizontal, vignetting, red_fringe, blue_fringe] =
        small_numbers(text)[..]
    else {
        return Optics::default();
    };
    Optics { distortion, vertical, horizontal, vignetting, red_fringe, blue_fringe, profile: None }
}

/// Numbers from -100 to 100, each clamped.
fn small_numbers(text: &str) -> Vec<i8> {
    let small = |v: f64| i8::try_from(whole_number(v).clamp(-100, 100)).unwrap_or(0);
    numbers(text).into_iter().map(small).collect()
}

fn tint_of(text: &str) -> Option<Tint> {
    let [hue, strength] = numbers(text)[..] else { return None };
    Tint::new(u16::try_from(whole_number(hue)).ok()?, u8::try_from(whole_number(strength)).ok()?)
}

fn whole_number(value: f64) -> i32 {
    if value.is_finite() { i32::saturating_from(value.round().clamp(-1000.0, 1000.0)) } else { -1 }
}

fn spot_of(text: &str) -> Option<Spot> {
    let [x, y, radius] = numbers(text)[..] else { return None };
    Spot::new(x, y, radius)
}

fn curve_of(text: &str) -> Curve {
    let point = |part: &str| {
        let (input, output) = part.split_once(',')?;
        Some([input.trim().parse().ok()?, output.trim().parse().ok()?])
    };
    Curve::new(text.split(';').filter_map(point))
}

fn crop_of(text: &str) -> Option<Crop> {
    let [left, top, right, bottom] = numbers(text)[..] else { return None };
    Crop::new(left, top, right, bottom)
}

fn tilt_of(text: &str) -> i16 {
    let degrees: f64 = text.trim().parse().unwrap_or(0.0);
    let limit = f64::from(MOST_TILT);
    if degrees.is_finite() {
        i16::saturating_from((degrees * 10.0).round().clamp(-limit, limit))
    } else {
        0
    }
}

fn levels_of(develop: &mut Develop, text: &str) -> bool {
    let parts: Vec<u8> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    if let [black, white] = parts[..] {
        levels(develop, black, white);
    }
    true
}

fn finish_of(text: &str) -> Finish {
    let text = text.trim();
    Finish::ALL.into_iter().find(|f| f.code().eq_ignore_ascii_case(text)).unwrap_or_default()
}
