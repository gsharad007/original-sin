use std::path::PathBuf;

/// How surely a library photo is a Takeout file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// The bytes are the same.
    Exact,
    /// It was taken at the same moment, in a compatible shape, by a
    /// compatible camera, and looks the same.
    Moment,
}

/// Why a Takeout file needs the user's choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// Library photos were taken at its moment, but none is surely it:
    /// there are several, or several Takeout files for the one, or the two
    /// do not look alike or could not be looked at.
    Burst,
    /// Its picture looks like one or more library photos.
    Lookalike,
    /// It is a video started at the same second as one or more of the
    /// library: the same recording, saved another way or cut.
    Recording,
    /// It is a bigger or less compressed version of a library photo.
    Richer,
    /// The Takeout holds a better version of it, which is imported.
    Poorer,
}

/// What to do with one Takeout file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Verdict {
    /// The library already holds it: skip it.
    Covered {
        /// The library photo that holds it.
        by: PathBuf,
        /// How surely.
        tier: Tier,
    },
    /// Another Takeout file has the same bytes, or is the motion photo that
    /// holds this clip, and that one is judged instead.
    Redundant {
        /// The Takeout file judged instead.
        of: PathBuf,
    },
    /// The library has nothing like it: copy it.
    Import,
    /// It may be in the library already: ask the user.
    Review {
        /// Why it is in doubt.
        doubt: Doubt,
        /// The library photos it may be; of a poorer one, the Takeout file
        /// that is better.
        candidates: Vec<PathBuf>,
    },
}

/// The verdict on one Takeout file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judgement {
    /// Where the file is, within the Takeout.
    pub takeout: PathBuf,
    /// What to do with it.
    pub verdict: Verdict,
}
