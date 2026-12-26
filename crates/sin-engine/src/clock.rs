use std::fs::{self, FileTimes};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The time now.
pub(crate) fn now() -> SystemTime {
    SystemTime::now()
}

pub(crate) fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or_else(|before| -clamp(before.duration()), clamp)
}

fn clamp(span: Duration) -> i64 {
    i64::try_from(span.as_secs()).unwrap_or(i64::MAX)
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
            assert_eq!(unix_seconds(system_time(seconds)), seconds);
        }
    }

    #[test]
    fn a_file_takes_the_time_it_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, b"x").unwrap();
        set_modified(&path, 1_710_000_000).unwrap();
        let read = fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(unix_seconds(read), 1_710_000_000);
    }

    #[test]
    fn a_missing_file_cannot_be_stamped() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_modified(&dir.path().join("none"), 5).is_err());
    }
}
