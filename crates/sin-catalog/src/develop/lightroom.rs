//! Lightroom's and Camera Raw's edits, as near as this app's recipe comes
//! (ADR 0050).
//!
//! Only process version 2012 and later settings are read: their names end
//! in 2012, or are Dehaze, Vibrance, Saturation and the like that kept
//! their meaning. Exposure is in stops, 66 of this app's units each, so the
//! slider's +/-100 holds a stop and a half. Lightroom's contrast is an S
//! curve where this app's is a straight slope, so it is halved. Blacks
//! taken down and whites taken up become this app's levels; the other way
//! there is nothing to match. Temperature is read only as the shift a JPEG
//! or TIFF gets; a raw file's is in kelvin, against a white balance this
//! app does not know. A crop is read only when it is not tilted and the
//! photo is not turned, where Lightroom's corners and this app's agree.
//! Settings marked as already applied to the pixels are left alone.

use super::{BANDS, Crop, Curve, Develop, Finish};

/// The namespace of Camera Raw's settings.
pub(crate) const CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

/// The settings read, by their name in [`CRS`]; `Orientation` is the
/// photo's turn as Lightroom wrote it in `tiff:Orientation`.
const NAMES: [&str; 25] = [
    "AlreadyApplied",
    "Exposure2012",
    "Contrast2012",
    "Highlights2012",
    "Shadows2012",
    "Whites2012",
    "Blacks2012",
    "Clarity2012",
    "Dehaze",
    "Vibrance",
    "Saturation",
    "IncrementalTemperature",
    "LuminanceSmoothing",
    "ConvertToGrayscale",
    "ToneCurvePV2012",
    "HasCrop",
    "CropLeft",
    "CropTop",
    "CropRight",
    "CropBottom",
    "CropAngle",
    "Orientation",
    "HueAdjustment",
    "SaturationAdjustment",
    "LuminanceAdjustment",
];

/// Whether a setting is one of [`NAMES`]; the colour bands' settings
/// carry their band after the name.
pub(crate) fn is_read(name: &str) -> bool {
    NAMES.iter().any(|known| name.starts_with(known))
}

/// The recipe Lightroom's settings come to, if they change anything.
#[must_use]
pub fn recipe(settings: &[(String, String)]) -> Option<Develop> {
    let found = Settings(settings);
    if found.is_true("AlreadyApplied") {
        return None;
    }
    let mut develop = Develop::default();
    found.tone(&mut develop);
    found.colour(&mut develop);
    develop.curve = found.curve();
    develop.crop = found.crop();
    (develop != Develop::default()).then_some(develop)
}

struct Settings<'a>(&'a [(String, String)]);

impl Settings<'_> {
    fn text(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, value)| value.trim())
    }

    fn number(&self, name: &str) -> f64 {
        let value = self.text(name).and_then(|v| v.trim_start_matches('+').parse::<f64>().ok());
        value.filter(|v| v.is_finite()).unwrap_or(0.0)
    }

    fn is_true(&self, name: &str) -> bool {
        self.text(name).is_some_and(|v| v.eq_ignore_ascii_case("true"))
    }

    fn tone(&self, develop: &mut Develop) {
        develop.exposure = slider(self.number("Exposure2012") * 66.0);
        develop.contrast = slider(self.number("Contrast2012") / 2.0);
        develop.highlights = slider(self.number("Highlights2012"));
        develop.shadows = slider(self.number("Shadows2012"));
        develop.black = level(-self.number("Blacks2012") / 4.0);
        develop.white = u8::MAX - level(self.number("Whites2012") / 4.0);
        develop.clarity = slider(self.number("Clarity2012"));
        develop.dehaze = slider(self.number("Dehaze"));
        develop.noise = slider(self.number("LuminanceSmoothing")).max(0).unsigned_abs();
    }

    fn colour(&self, develop: &mut Develop) {
        let saturation = self.number("Vibrance").mul_add(0.5, self.number("Saturation"));
        develop.saturation = slider(saturation);
        develop.warmth = slider(self.number("IncrementalTemperature"));
        if self.is_true("ConvertToGrayscale") {
            develop.finish = Finish::BlackWhite;
        }
        for (band, (name, _)) in BANDS.iter().enumerate() {
            develop.bands.hue[band] = slider(self.number(&format!("HueAdjustment{name}")));
            let saturation = self.number(&format!("SaturationAdjustment{name}"));
            develop.bands.saturation[band] = slider(saturation);
            let lightness = self.number(&format!("LuminanceAdjustment{name}"));
            develop.bands.lightness[band] = slider(lightness);
        }
    }

    /// The tone curve, its points written `input, output` and kept here
    /// one after another with `;` between.
    fn curve(&self) -> Curve {
        let point = |text: &str| {
            let (input, output) = text.split_once(',')?;
            Some([input.trim().parse().ok()?, output.trim().parse().ok()?])
        };
        let points = self.text("ToneCurvePV2012").unwrap_or_default().split(';');
        Curve::new(points.filter_map(point))
    }

    fn crop(&self) -> Option<Crop> {
        let upright = self.text("Orientation").is_none_or(|turn| turn == "1");
        let level = self.number("CropAngle").abs() < 0.01;
        let edges = ["CropLeft", "CropTop", "CropRight", "CropBottom"].map(|e| self.number(e));
        let whole = edges.iter().zip([0.0, 0.0, 1.0, 1.0]).all(|(e, w)| (e - w).abs() < 1e-4);
        let [left, top, right, bottom] = edges;
        (self.is_true("HasCrop") && upright && level && !whole)
            .then(|| Crop::new(left, top, right, bottom))
            .flatten()
    }
}

#[expect(clippy::cast_possible_truncation, reason = "clamped to -100..=100 first")]
const fn slider(value: f64) -> i8 {
    value.round().clamp(-100.0, 100.0) as i8
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=64 first"
)]
const fn level(value: f64) -> u8 {
    value.round().clamp(0.0, 64.0) as u8
}

#[cfg(test)]
mod tests;
