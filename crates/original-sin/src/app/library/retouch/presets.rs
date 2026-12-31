//! Presets: looks kept by name, to give other photos in one click. A
//! preset keeps every setting but what is placed on its photo's own
//! picture, and giving it keeps each photo's crop and placed fixes.

use sin_catalog::develop::{Adjust, Preset};

use super::super::{Cmd, Library};

impl Library {
    /// Keeps the current photo's look under the name typed, in place of a
    /// preset of the same name.
    pub(super) fn save_preset(&mut self) {
        let name = self.retouch.preset_name.trim().to_owned();
        let look = self.current_develop().map(|recipe| recipe.look()).unwrap_or_default();
        self.notice = Some(if name.is_empty() {
            "Type a name for the preset first.".to_owned()
        } else if look.is_untouched() {
            "This photo has no edits to keep as a preset.".to_owned()
        } else {
            let preset = Preset { name: name.clone(), look };
            self.retouch.forgotten.retain(|(_, gone)| gone.name != name);
            let presets = &mut self.retouch.presets;
            match presets.iter_mut().find(|kept| kept.name == preset.name) {
                Some(kept) => *kept = preset,
                None => presets.push(preset),
            }
            self.retouch.preset_name.clear();
            format!("Kept the preset \u{201c}{name}\u{201d}.")
        });
    }

    /// Gives the preset at `at` to the chosen photos.
    pub(super) fn apply_preset(&mut self, at: usize) -> Vec<Cmd> {
        let Some(look) = self.retouch.presets.get(at).map(|preset| preset.look.clone()) else {
            return Vec::new();
        };
        self.adjust(Adjust::Look(look))
    }

    /// Forgets the preset at `at`, until it is brought back.
    pub(super) fn forget_preset(&mut self, at: usize) {
        if at < self.retouch.presets.len() {
            let preset = self.retouch.presets.remove(at);
            let forgot = format!("Forgot the preset \u{201c}{}\u{201d}.", preset.name);
            self.notice = Some(forgot + " It can be brought back under Presets.");
            self.retouch.forgotten.push((at, preset));
        }
    }

    /// Puts the preset forgotten last back where it was.
    pub(super) fn bring_back_preset(&mut self) {
        let Some((at, preset)) = self.retouch.forgotten.pop() else { return };
        self.notice = Some(format!("Brought back the preset \u{201c}{}\u{201d}.", preset.name));
        let presets = &mut self.retouch.presets;
        presets.insert(at.min(presets.len()), preset);
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::develop::{Crop, Develop, Finish};

    use super::super::Msg;
    use super::super::tests::{recipe, viewing};
    use super::*;

    fn saved(library: &mut Library, name: &str) {
        drop(library.retouch(Msg::PresetName(name.to_owned())));
        drop(library.retouch(Msg::SavePreset));
    }

    #[test]
    fn a_photos_look_is_kept_by_name_and_replaced_by_the_same_name() {
        let mut library = viewing(&["a.jpg", "b.jpg"]);
        saved(&mut library, "Warm");
        assert!(library.notice.as_deref().is_some_and(|n| n.contains("no edits")));
        drop(library.retouch(Msg::Adjust(Adjust::Crop(Crop::new(0.1, 0.1, 0.9, 0.9)))));
        saved(&mut library, "Warm");
        assert!(library.retouch.presets.is_empty(), "a crop alone is no look");
        drop(library.retouch(Msg::Adjust(Adjust::Exposure(30))));
        saved(&mut library, "  ");
        assert!(library.notice.as_deref().is_some_and(|n| n.contains("Type a name")));
        saved(&mut library, " Warm ");
        assert_eq!(library.retouch.presets.len(), 1);
        assert_eq!(library.retouch.presets[0].look, Develop { exposure: 30, ..Develop::default() });
        assert!(library.retouch.preset_name.is_empty(), "the name is cleared once kept");
        drop(library.retouch(Msg::Adjust(Adjust::Finish(Finish::Sepia))));
        saved(&mut library, "Warm");
        assert_eq!(library.retouch.presets.len(), 1);
        assert_eq!(library.retouch.presets[0].look.finish, Finish::Sepia);
    }

    #[test]
    fn a_preset_is_given_keeping_each_photos_crop_and_can_be_forgotten() {
        let mut library = viewing(&["a.jpg", "b.jpg"]);
        let look = Develop { exposure: 20, finish: Finish::BlackWhite, ..Develop::default() };
        library.retouch.presets.push(Preset { name: "Mono".into(), look });
        let crop = Adjust::Crop(Crop::new(0.2, 0.2, 0.8, 0.8));
        drop(library.retouch(Msg::Adjust(crop)));
        let saved = library.retouch(Msg::ApplyPreset(0));
        assert!(matches!(&saved[..], [Cmd::Write { .. }]));
        let given = recipe(&library, 0);
        assert!(given.crop.is_some() && given.exposure == 20);
        assert_eq!(given.finish, Finish::BlackWhite);
        assert_eq!(library.retouch(Msg::ApplyPreset(5)), []);
        drop(library.retouch(Msg::ForgetPreset(1)));
        drop(library.retouch(Msg::ForgetPreset(0)));
        assert_eq!(library.retouch.presets, []);
    }

    #[test]
    fn forgotten_presets_are_named_and_come_back_where_they_were() {
        let mut library = viewing(&["a.jpg"]);
        let look = Develop { exposure: 20, ..Develop::default() };
        let names = ["Mono", "Warm", "Film"];
        let presets = names.map(|name| Preset { name: name.into(), look: look.clone() });
        library.retouch.presets = presets.to_vec();
        drop(library.retouch(Msg::ForgetPreset(1)));
        assert!(library.notice.as_deref().is_some_and(|n| n.contains("\u{201c}Warm\u{201d}")));
        drop(library.retouch(Msg::ForgetPreset(0)));
        drop(library.retouch(Msg::BringBackPreset));
        drop(library.retouch(Msg::BringBackPreset));
        assert_eq!(library.retouch.presets, presets);
        assert_eq!(library.retouch(Msg::BringBackPreset), [], "nothing more to bring back");
        assert_eq!(library.retouch.presets.len(), 3);
        drop(library.retouch(Msg::ForgetPreset(2)));
        drop(library.retouch(Msg::Adjust(Adjust::Exposure(30))));
        saved(&mut library, "Film");
        assert_eq!(library.retouch.forgotten, [], "one of its name took its place");
    }
}
