//! What a Takeout says of a photo beside it, kept apart from what the photo
//! says of itself.

use super::Facts;
use crate::moment::UtcSecond;
use crate::place::Place;

/// How Android names a file it put in its bin: `.trashed-1744119046-a.jpg`
/// is `a.jpg`, to be deleted at that second.
const TRASHED: &str = ".trashed-";

/// What the file beside a Takeout's photo says of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Google {
    /// When it was taken, in universal time.
    pub taken: Option<UtcSecond>,
    /// Where it was taken.
    pub place: Option<Place>,
    /// Its caption.
    pub caption: Option<String>,
    /// Whether it is in the bin of Google Photos.
    pub is_trashed: bool,
}

/// What a file's date rests on, the surest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dated {
    /// The file says when it was taken by its own clock.
    Itself,
    /// The file gives universal time only, put on the clock it was likely
    /// taken by.
    Zone,
    /// Google says when it was taken, put on the clock it was likely taken
    /// by.
    Google,
    /// Only the file's name says when.
    Name,
    /// Nothing says so: it is when the file was last changed.
    Changed,
    /// Nothing is known.
    Unknown,
}

impl Facts {
    /// When it was taken, in universal time: as Google says, or else as the
    /// file does.
    #[must_use]
    pub fn taken_utc(&self) -> Option<UtcSecond> {
        self.google.as_ref().and_then(|google| google.taken).or(self.utc)
    }

    /// The universal times it was taken, as the file and Google say: they
    /// may differ.
    pub(crate) fn seconds(&self) -> impl Iterator<Item = UtcSecond> {
        self.utc.into_iter().chain(self.google.as_ref().and_then(|google| google.taken))
    }

    /// What its date rests on.
    #[must_use]
    pub fn dated(&self) -> Dated {
        let by_google = self.google.as_ref().is_some_and(|google| google.taken.is_some());
        match (self.local, self.taken_utc()) {
            (Some(_), _) if !self.clock_guessed => Dated::Itself,
            (_, Some(_)) if by_google => Dated::Google,
            (_, Some(_)) => Dated::Zone,
            _ if self.named.is_some() => Dated::Name,
            _ => self.modified.map_or(Dated::Unknown, |_| Dated::Changed),
        }
    }

    /// Whether someone put the file in a bin, that of an Android phone or of
    /// Google Photos.
    #[must_use]
    pub fn is_trashed(&self) -> bool {
        self.google.as_ref().is_some_and(|google| google.is_trashed)
            || self.name_before_trash().is_some()
    }

    /// The name the file had before a phone put it in its bin; none if it
    /// is not in one.
    #[must_use]
    pub fn name_before_trash(&self) -> Option<&str> {
        // WHY: asked of every photo whenever some are chosen, and taking a path apart is far slower than a look at it
        if self.path.to_str().is_some_and(|path| !path.contains(TRASHED)) {
            return None;
        }
        before_trash(self.path.file_name()?.to_str()?)
    }
}

pub(crate) fn before_trash(name: &str) -> Option<&str> {
    let (deleted_at, name) = name.strip_prefix(TRASHED)?.split_once('-')?;
    let is_second = !deleted_at.is_empty() && deleted_at.bytes().all(|b| b.is_ascii_digit());
    (is_second && !name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::MediaKind;
    use crate::hash::ContentHash;
    use crate::moment::LocalSecond;

    fn file(path: &str) -> Facts {
        Facts::bare(path.into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]))
    }

    #[test]
    fn only_the_names_a_phone_gives_are_those_of_its_bin() {
        let before = |name: &str| file(name).name_before_trash().map(str::to_owned);
        assert_eq!(before("d/.trashed-1744119046-a-b.jpg").as_deref(), Some("a-b.jpg"));
        for other in ["a.jpg", ".trashed-a.jpg", ".trashed--a.jpg", ".trashed-1x-a", ".trashed-1-"]
        {
            assert_eq!(before(other), None, "{other}");
            assert!(!file(other).is_trashed(), "{other}");
        }
        assert!(file(".trashed-1-a.jpg").is_trashed());
        let in_google = |is_trashed| Facts {
            google: Some(Box::new(Google { is_trashed, ..Google::default() })),
            ..file("a.jpg")
        };
        assert!(in_google(true).is_trashed() && !in_google(false).is_trashed());
    }

    #[test]
    fn a_date_says_what_it_rests_on() {
        let second = Some(UtcSecond::from_unix(9));
        let local = Some(LocalSecond::from_unix(9));
        let google = |taken| Some(Box::new(Google { taken, ..Google::default() }));
        let changed = Facts { modified: second, google: google(None), ..file("a.jpg") };
        assert_eq!((file("a.jpg").dated(), changed.dated()), (Dated::Unknown, Dated::Changed));
        let named = Facts { named: second, local, clock_guessed: true, ..changed };
        assert_eq!((named.dated(), named.stamp()), (Dated::Name, second));
        let zone = Facts { utc: second, ..named };
        assert_eq!(zone.dated(), Dated::Zone);
        let told = Facts { google: google(second), ..zone };
        assert_eq!(told.dated(), Dated::Google);
        assert_eq!(Facts { clock_guessed: false, ..told }.dated(), Dated::Itself);
    }

    #[test]
    fn what_google_says_of_the_time_goes_before_what_the_file_does() {
        let (its, googles) = (UtcSecond::from_unix(1), UtcSecond::from_unix(2));
        let own = Facts { utc: Some(its), ..file("a.jpg") };
        assert_eq!(own.taken_utc(), Some(its));
        let google = |taken| Some(Box::new(Google { taken, ..Google::default() }));
        assert_eq!(Facts { google: google(None), ..own.clone() }.taken_utc(), Some(its));
        assert_eq!(Facts { google: google(Some(googles)), ..own }.taken_utc(), Some(googles));
    }
}
