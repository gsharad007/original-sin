use std::fs::{self, FileTimes};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sin_core::UtcSecond;

const NANOS: i64 = 1_000_000_000;

/// When a file was last changed, in nanoseconds since 1970, as fine as its
/// disk keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Changed(i64);

impl Changed {
    pub(crate) const fn from_nanos(nanos: i64) -> Self {
        Self(nanos)
    }

    pub(crate) const fn from_second(second: UtcSecond) -> Self {
        Self(second.unix().saturating_mul(NANOS))
    }

    pub(crate) fn of(time: SystemTime) -> Self {
        let nanos = |span: Duration| i64::try_from(span.as_nanos()).unwrap_or(i64::MAX);
        let since = time.duration_since(UNIX_EPOCH);
        Self(since.map_or_else(|before| -nanos(before.duration()), nanos))
    }

    pub(crate) const fn nanos(self) -> i64 {
        self.0
    }

    pub(crate) const fn second(self) -> UtcSecond {
        UtcSecond::from_unix(self.0.div_euclid(NANOS))
    }
}

/// The time now.
pub(crate) fn now() -> SystemTime {
    SystemTime::now()
}

pub(crate) fn system_time(seconds: i64) -> SystemTime {
    let span = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 { UNIX_EPOCH - span } else { UNIX_EPOCH + span }
}

pub(crate) fn set_modified(path: &Path, seconds: i64) -> io::Result<()> {
    fs::File::options()
        .write(true)
        .open(path)?
        .set_times(FileTimes::new().set_modified(system_time(seconds)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_round_trip_either_side_of_the_epoch() {
        for seconds in [-86_400, -1, 0, 1, 1_710_000_000] {
            assert_eq!(Changed::of(system_time(seconds)).second().unix(), seconds);
        }
    }

    #[test]
    fn a_change_is_told_to_the_nanosecond_and_its_second_is_the_one_it_is_in() {
        let half = Duration::from_millis(500);
        let after = Changed::of(system_time(7) + half);
        assert_eq!((after.nanos(), after.second().unix()), (7_500_000_000, 7));
        let before = Changed::of(system_time(-7) + half);
        assert_eq!((before.nanos(), before.second().unix()), (-6_500_000_000, -7));
        assert_eq!(Changed::from_nanos(7_500_000_000), after);
        assert_eq!(Changed::from_second(UtcSecond::from_unix(7)).nanos(), 7_000_000_000);
    }

    #[test]
    fn a_file_takes_the_time_it_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, b"x").unwrap();
        set_modified(&path, 1_710_000_000).unwrap();
        let read = fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(Changed::of(read).nanos(), 1_710_000_000 * NANOS);
    }

    #[test]
    fn a_missing_file_cannot_be_stamped() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_modified(&dir.path().join("none"), 5).is_err());
    }
}
