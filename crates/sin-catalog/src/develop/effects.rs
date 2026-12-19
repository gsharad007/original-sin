//! Picasa's effects: a look laid over the developed photo, from a soft glow
//! to black and white with one part left in colour.

use super::Spot;

/// The photo washed in one hue, keeping its light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tint {
    hue: u16,
    strength: u8,
}

impl Tint {
    /// `hue` in degrees round the colour wheel; `strength` from 1 to 100,
    /// how much of the photo's own colour gives way.
    #[must_use]
    pub fn new(hue: u16, strength: u8) -> Option<Self> {
        (strength > 0).then(|| Self { hue: hue % 360, strength: strength.min(100) })
    }

    /// The hue, in degrees round the colour wheel.
    #[must_use]
    pub const fn hue(self) -> u16 {
        self.hue
    }

    /// How much of the photo's own colour gives way, from 1 to 100.
    #[must_use]
    pub const fn strength(self) -> u8 {
        self.strength
    }
}

/// Every effect on one photo. None is on by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Effects {
    /// Darker corners below zero, lighter above, from -100 to 100.
    pub vignette: i8,
    /// Film grain, from 0 to 100.
    pub grain: u8,
    /// A soft glow around the light parts, from 0 to 100.
    pub glow: u8,
    /// A blur that grows away from the middle, from 0 to 100.
    pub soft_focus: u8,
    /// The photo washed in one hue, if at all.
    pub tint: Option<Tint>,
    /// Black and white as if shot through a filter of this hue, in degrees.
    pub filter: Option<u16>,
    /// Colour kept only inside this circle on the camera picture; the rest
    /// turns black and white.
    pub focal: Option<Spot>,
}

impl Effects {
    /// Whether every effect is off.
    #[must_use]
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// One effect turned on, off or up, on every chosen photo alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Sets the vignette, from -100 to 100.
    Vignette(i8),
    /// Sets the grain, up to 100.
    Grain(u8),
    /// Sets the glow, up to 100.
    Glow(u8),
    /// Sets the soft focus, up to 100.
    SoftFocus(u8),
    /// Washes the photo in one hue, or stops.
    Tint(Option<Tint>),
    /// Turns black and white through a filter of this hue, or stops.
    Filter(Option<u16>),
    /// Keeps colour only inside this circle, or everywhere.
    Focal(Option<Spot>),
}

impl Effect {
    /// Makes the change to `effects`, keeping each value within its range.
    pub fn apply(self, effects: &mut Effects) {
        match self {
            Self::Vignette(amount) => effects.vignette = amount.clamp(-100, 100),
            Self::Grain(amount) => effects.grain = amount.min(100),
            Self::Glow(amount) => effects.glow = amount.min(100),
            Self::SoftFocus(amount) => effects.soft_focus = amount.min(100),
            Self::Tint(tint) => effects.tint = tint,
            Self::Filter(hue) => effects.filter = hue.map(|h| h % 360),
            Self::Focal(spot) => effects.focal = spot,
        }
    }
}

/// A hue at full strength: red, green and blue from 0 to 1.
#[must_use]
pub fn hue_colour(hue: u16) -> [f64; 3] {
    let rise = f64::from(hue % 60) / 60.0;
    let fall = 1.0 - rise;
    match hue % 360 / 60 {
        0 => [1.0, rise, 0.0],
        1 => [fall, 1.0, 0.0],
        2 => [0.0, 1.0, rise],
        3 => [0.0, fall, 1.0],
        4 => [rise, 0.0, 1.0],
        _ => [1.0, 0.0, fall],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned_up(effects: &[Effect]) -> Effects {
        let mut all = Effects::default();
        for effect in effects {
            effect.apply(&mut all);
        }
        all
    }

    #[test]
    fn effects_clamp() {
        let effects = turned_up(&[
            Effect::Vignette(-120),
            Effect::Grain(150),
            Effect::Glow(130),
            Effect::SoftFocus(255),
            Effect::Tint(Tint::new(400, 180)),
            Effect::Filter(Some(370)),
        ]);
        let soft = (effects.vignette, effects.grain, effects.glow, effects.soft_focus);
        assert_eq!(soft, (-100, 100, 100, 100));
        let tint = effects.tint.expect("tint");
        assert_eq!((tint.hue(), tint.strength(), effects.filter), (40, 100, Some(10)));
    }

    #[test]
    fn effects_turn_off() {
        assert!(Effects::default().is_none() && Tint::new(10, 0).is_none());
        let spot = Spot::new(0.5, 0.4, 0.2);
        let mut effects = turned_up(&[Effect::Focal(spot), Effect::Tint(Tint::new(5, 5))]);
        assert_eq!(effects.focal, spot);
        Effect::Tint(None).apply(&mut effects);
        assert!(effects.tint.is_none() && !effects.is_none());
    }

    #[test]
    fn hues_go_round_the_wheel() {
        assert_eq!(hue_colour(0), [1.0, 0.0, 0.0]);
        assert_eq!(hue_colour(120), [0.0, 1.0, 0.0]);
        assert_eq!(hue_colour(240), [0.0, 0.0, 1.0]);
        assert_eq!(hue_colour(360), hue_colour(0));
        assert_eq!(hue_colour(30), [1.0, 0.5, 0.0]);
        assert_eq!(hue_colour(90), [0.5, 1.0, 0.0]);
        assert_eq!(hue_colour(180), [0.0, 1.0, 1.0]);
        assert_eq!(hue_colour(210), [0.0, 0.5, 1.0]);
        assert_eq!(hue_colour(270), [0.5, 0.0, 1.0]);
        assert_eq!(hue_colour(330), [1.0, 0.0, 0.5]);
    }
}
