//! The screen's colours: standard sRGB, wide Display P3, or the screen's
//! own ICC profile. Every photo is shown turned into them.

use std::path::PathBuf;

use super::{Cmd, Library};

/// What the screen shows, for the photos to be turned into.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Colours {
    /// sRGB, as most screens show.
    #[default]
    Standard,
    /// Display P3, as many laptops and newer monitors show.
    Wide,
    /// What the screen's own profile says, as its maker or a calibration
    /// made it.
    Profile(PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    Choose(Colours),
    /// Ask for the screen's profile file.
    PickProfile,
    /// The profile chosen cannot be used, and why.
    Unusable(String),
}

impl Library {
    pub(super) fn colours(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Choose(colours) => self.screen = colours,
            Msg::PickProfile => return vec![Cmd::PickProfile],
            Msg::Unusable(why) => {
                self.screen = Colours::Standard;
                self.notice = Some(format!("The screen profile cannot be used: {why}."));
            }
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_is_picked_kept_and_dropped_if_it_cannot_be_used() {
        let mut library = Library::default();
        assert_eq!(library.screen, Colours::Standard);
        assert_eq!(library.colours(Msg::PickProfile), [Cmd::PickProfile]);
        let file = PathBuf::from("/screen.icc");
        assert_eq!(library.colours(Msg::Choose(Colours::Profile(file.clone()))), []);
        assert_eq!(library.screen, Colours::Profile(file));
        drop(library.colours(Msg::Unusable("it is not a profile".into())));
        assert_eq!(library.screen, Colours::Standard);
        let notice = library.notice.as_deref().unwrap_or_default();
        assert_eq!(notice, "The screen profile cannot be used: it is not a profile.");
    }
}
