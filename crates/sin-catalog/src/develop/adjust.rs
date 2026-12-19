use super::curve::Curve;
use super::effects::Effect;
use super::hues::{Bands, Neutral, Part};
use super::local::Local;
use super::mend::Patch;
use super::optics::Optic;
use super::{Crop, Develop, Finish, MOST_TILT, Spot};

/// One change to a recipe, applied to every chosen photo alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adjust {
    /// Crops to this part of the straightened picture, or takes the crop off.
    Crop(Option<Crop>),
    /// Straightens by this many tenths of a degree clockwise, within the most
    /// allowed.
    Straighten(i16),
    /// Fixes a red eye.
    AddRedEye(Spot),
    /// Takes every red-eye fix away.
    ClearRedEye,
    /// Heals or covers a blemish.
    AddPatch(Patch),
    /// Takes the last patch away.
    UndoPatch,
    /// Takes every patch away.
    ClearPatches,
    /// Turns automatic contrast on or off.
    AutoContrast(bool),
    /// Turns automatic colour on or off.
    AutoColour(bool),
    /// Automatic contrast and colour together, as Picasa's I'm Feeling Lucky.
    Lucky,
    /// Sets the exposure slider.
    Exposure(i8),
    /// Sets the contrast slider.
    Contrast(i8),
    /// Sets the shadows slider.
    Shadows(i8),
    /// Sets the midtones slider.
    Midtones(i8),
    /// Sets the highlights slider.
    Highlights(i8),
    /// Sets the saturation slider.
    Saturation(i8),
    /// Sets the warmth slider.
    Warmth(i8),
    /// Maps these input levels to black and white, if the first is below the
    /// second.
    Levels(u8, u8),
    /// Sets sharpening, up to 100.
    Sharpen(u8),
    /// Finishes in colour, black and white, or sepia.
    Finish(Finish),
    /// Sets the tone curve.
    Curve(Curve),
    /// Adds a local adjustment.
    AddLocal(Local),
    /// Replaces the local adjustment at an index.
    SetLocal(usize, Local),
    /// Takes away the local adjustment at an index.
    RemoveLocal(usize),
    /// Changes one effect.
    Effect(Effect),
    /// White balance from a picked colour, or none for the camera's own.
    Neutral(Option<Neutral>),
    /// One band's hue, saturation or lightness.
    Band(usize, Part, i8),
    /// Every band of hues back as the camera gave it.
    ClearBands,
    /// Sets noise reduction, up to 100.
    Noise(u8),
    /// Sets the clarity slider.
    Clarity(i8),
    /// Sets the dehaze slider.
    Dehaze(i8),
    /// Changes one lens or perspective correction.
    Optic(Optic),
    /// Replaces the whole recipe: pasting, or resetting with the default.
    All(Develop),
    /// Gives a preset's look, keeping each photo's crop, straightening and
    /// what is placed on its picture.
    Look(Develop),
}

pub(super) fn slider(value: i8) -> i8 {
    value.clamp(-100, 100)
}

impl Adjust {
    /// Makes the change to `develop`, keeping each value within its range.
    pub fn apply(&self, develop: &mut Develop) {
        match self {
            Self::Curve(curve) => develop.curve.clone_from(curve),
            Self::AddLocal(local) => develop.local.push(local.clamped()),
            Self::SetLocal(at, local) => set_local(develop, *at, *local),
            Self::RemoveLocal(at) => remove_local(develop, *at),
            Self::Effect(effect) => effect.apply(&mut develop.effects),
            Self::Optic(optic) => optic.apply(&mut develop.optics),
            Self::All(all) => develop.clone_from(all),
            Self::Look(look) => *develop = develop.with_look(look),
            other => other.apply_retouch(develop),
        }
    }

    /// The crop, the tilt, red eyes and healing patches.
    fn apply_retouch(&self, develop: &mut Develop) {
        match self {
            Self::Crop(crop) => develop.crop = *crop,
            Self::Straighten(tilt) => develop.straighten = (*tilt).clamp(-MOST_TILT, MOST_TILT),
            Self::AddRedEye(spot) => develop.red_eye.push(*spot),
            Self::ClearRedEye => develop.red_eye.clear(),
            Self::AddPatch(patch) => develop.patches.push(*patch),
            Self::UndoPatch => drop(develop.patches.pop()),
            Self::ClearPatches => develop.patches.clear(),
            tone => tone.apply_tone(develop),
        }
    }

    /// The automatic fixes, levels, sharpening and finish.
    fn apply_tone(&self, develop: &mut Develop) {
        match self {
            Self::AutoContrast(on) => develop.auto_contrast = *on,
            Self::AutoColour(on) => develop.auto_colour = *on,
            Self::Lucky => (develop.auto_contrast, develop.auto_colour) = (true, true),
            Self::Levels(black, white) => levels(develop, *black, *white),
            Self::Sharpen(v) => develop.sharpen = (*v).min(100),
            Self::Finish(finish) => develop.finish = *finish,
            other => other.apply_slider(develop),
        }
    }

    /// The light and colour sliders.
    fn apply_slider(&self, develop: &mut Develop) {
        match self {
            Self::Exposure(v) => develop.exposure = slider(*v),
            Self::Contrast(v) => develop.contrast = slider(*v),
            Self::Shadows(v) => develop.shadows = slider(*v),
            Self::Midtones(v) => develop.midtones = slider(*v),
            Self::Highlights(v) => develop.highlights = slider(*v),
            Self::Saturation(v) => develop.saturation = slider(*v),
            Self::Warmth(v) => develop.warmth = slider(*v),
            other => other.apply_detail(develop),
        }
    }

    fn apply_detail(&self, develop: &mut Develop) {
        match self {
            Self::Neutral(neutral) => develop.neutral = *neutral,
            Self::Band(band, part, v) => develop.bands.set(*band, *part, *v),
            Self::ClearBands => develop.bands = Bands::default(),
            Self::Noise(v) => develop.noise = (*v).min(100),
            Self::Clarity(v) => develop.clarity = slider(*v),
            Self::Dehaze(v) => develop.dehaze = slider(*v),
            _ => {}
        }
    }
}

fn remove_local(develop: &mut Develop, at: usize) {
    if at < develop.local.len() {
        develop.local.remove(at);
    }
}

fn set_local(develop: &mut Develop, at: usize, local: Local) {
    if let Some(slot) = develop.local.get_mut(at) {
        *slot = local.clamped();
    }
}

pub(super) const fn levels(develop: &mut Develop, black: u8, white: u8) {
    if black < white {
        (develop.black, develop.white) = (black, white);
    }
}
