//! Looks kept to apply to other photos: a recipe less what is placed on
//! its own picture.

use super::{Develop, Effects, Optics, properties, take};

/// A named look.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Preset {
    /// The look's name.
    pub name: String,
    /// The edits it gives.
    pub look: Develop,
}

impl Develop {
    /// The settings that suit any photo: this recipe less what is placed
    /// on its own picture, which is the crop, the straightening, red-eye
    /// fixes, patches, local areas, the focal circle and the lens profile
    /// worked out for it.
    #[must_use]
    pub fn look(&self) -> Self {
        let effects = Effects { focal: None, ..self.effects };
        let optics = Optics { profile: None, ..self.optics.clone() };
        Self {
            optics,
            crop: None,
            straighten: 0,
            red_eye: Vec::new(),
            patches: Vec::new(),
            local: Vec::new(),
            effects,
            ..self.clone()
        }
    }

    /// This recipe with `look`'s settings in place of its own, keeping
    /// what is placed on its picture.
    #[must_use]
    pub fn with_look(&self, look: &Self) -> Self {
        let effects = Effects { focal: self.effects.focal, ..look.effects };
        let optics = Optics { profile: self.optics.profile.clone(), ..look.optics.clone() };
        Self {
            optics,
            crop: self.crop,
            straighten: self.straighten,
            red_eye: self.red_eye.clone(),
            patches: self.patches.clone(),
            local: self.local.clone(),
            effects,
            ..look.look()
        }
    }
}

impl Preset {
    /// The look of `recipe`, kept as `name`.
    #[must_use]
    pub fn new(name: &str, recipe: &Develop) -> Self {
        Self { name: flat(name), look: recipe.look() }
    }

    /// The preset as one line: its name, then each setting as
    /// `Name=value`, apart by tabs.
    #[must_use]
    pub fn to_line(&self) -> String {
        let settings = properties(&self.look)
            .into_iter()
            .map(|(name, value)| format!("\t{}={}", name.trim_start_matches("sin:"), flat(&value)));
        std::iter::once(self.name.clone()).chain(settings).collect()
    }

    /// A preset from a line [`Self::to_line`] wrote. Settings it does not
    /// know are passed over; a line with no name is none.
    pub fn from_line(line: &str) -> Option<Self> {
        let mut fields = line.split('\t');
        let name = fields.next().map(str::trim).filter(|name| !name.is_empty())?.to_owned();
        let mut look = Develop::default();
        for (setting, value) in fields.filter_map(|field| field.split_once('=')) {
            take(&mut look, setting, value);
        }
        Some(Self { name, look: look.look() })
    }
}

/// Text on one line, with no tabs.
fn flat(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::tests::everything;
    use crate::develop::{Adjust, Crop, Effect, Finish, Spot};

    #[test]
    fn a_look_leaves_out_what_is_placed_on_the_picture() {
        let recipe = everything();
        let look = recipe.look();
        assert!(look.crop.is_none() && look.straighten == 0 && look.local.is_empty());
        assert!(look.red_eye.is_empty() && look.patches.is_empty() && look.effects.focal.is_none());
        assert!(recipe.optics.profile.is_some() && look.optics.profile.is_none());
        let unprofiled = Optics { profile: None, ..recipe.optics };
        assert_eq!(
            (look.exposure, look.bands, &look.optics),
            (recipe.exposure, recipe.bands, &unprofiled)
        );
        assert_eq!(look.look(), look, "a look of a look is itself");
    }

    #[test]
    fn a_look_applied_keeps_the_photos_own_placing() {
        let mut photo =
            Develop { crop: Crop::new(0.1, 0.1, 0.9, 0.9), straighten: 12, ..Develop::default() };
        Adjust::Effect(Effect::Focal(Spot::new(0.4, 0.4, 0.2))).apply(&mut photo);
        Adjust::Exposure(-30).apply(&mut photo);
        let look = Develop { exposure: 25, finish: Finish::Sepia, ..everything().look() };
        let given = photo.with_look(&look);
        assert_eq!((given.crop, given.straighten), (photo.crop, photo.straighten));
        assert_eq!(given.effects.focal, photo.effects.focal);
        assert_eq!((given.exposure, given.finish), (25, Finish::Sepia));
        assert_eq!(given.look(), look);
        assert_eq!(Develop::default().with_look(&everything()), everything().look());
        let mut through = photo.clone();
        Adjust::Look(look).apply(&mut through);
        assert_eq!(through, given);
    }

    #[test]
    fn presets_go_through_a_line_of_text_and_back() {
        let preset = Preset::new("  Warm\tfilm\n", &everything());
        assert_eq!(preset.name, "Warm film");
        let line = preset.to_line();
        assert!(!line.contains('\n') && line.starts_with("Warm film\t"));
        assert_eq!(Preset::from_line(&line), Some(preset));
        let plain = Preset::new("Nothing", &Develop::default());
        assert_eq!(plain.to_line(), "Nothing");
        assert_eq!(Preset::from_line("Nothing"), Some(plain));
        let odd = Preset::from_line("Odd\tExposure=40\tUnknown=3\tno equals").expect("named");
        assert_eq!(odd.look, Develop { exposure: 40, ..Develop::default() });
        let placed = Preset::from_line("Placed\tStraighten=50").expect("named");
        assert_eq!(placed.look.straighten, 0, "placing is never part of a preset");
        assert_eq!(Preset::from_line("\tExposure=40"), None);
        assert_eq!(Preset::from_line(""), None);
    }
}
