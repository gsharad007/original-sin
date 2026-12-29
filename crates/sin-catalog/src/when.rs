//! Dates and times the user types or another tool wrote.
//!
//! Those are a moment, `2024-03-01 10:00`,
//! `2024:03:01 10:00:00`, `2024-03-01T10:00:00+02:00`, and shifts such as
//! `+2h`, `-1d 30m`; and dates known only roughly, such as `June 1987`.

use sin_cast::SaturatingFrom;
use sin_core::LocalSecond;

mod dated;
mod rough;

pub use dated::{Days, When, days_text, iso_text, month_of, whole_month};

/// When something was, as typed or written: a wall-clock time, or a date
/// known only roughly, such as `June 1987`, `about 1987` or `1980s`.
#[must_use]
pub fn said(text: &str) -> Option<When> {
    parse(text).map(When::At).or_else(|| rough::parse(text))
}

/// A wall-clock time. The date is required, with all four digits of its
/// year; a missing time means midnight, missing seconds mean zero, and a time
/// zone or fraction is ignored.
#[must_use]
pub fn parse(text: &str) -> Option<LocalSecond> {
    let text = text.trim().replace('T', " ");
    let (date, time) = text.split_once(' ').unwrap_or((text.as_str(), ""));
    let date: Vec<&str> = date.split(['-', ':', '/', '.']).collect();
    let [year, month, day] = date[..] else { return None };
    let time = time.trim();
    let clock = time.split(['+', '-', 'Z', 'z']).next().unwrap_or_default();
    let clock = clock.split('.').next().unwrap_or_default();
    let mut parts: Vec<&str> = clock.split(':').filter(|p| !p.is_empty()).collect();
    if parts.len() > 3 || year.len() != 4 {
        return None;
    }
    parts.resize(3, "00");
    let [hour, minute, second] = parts[..] else { return None };
    let padded = format!("{year}:{month:0>2}:{day:0>2} {hour:0>2}:{minute:0>2}:{second:0>2}");
    LocalSecond::parse_exif(&padded)
}

/// Seconds in a shift like `+2h`, `-1d 30m` or `90s`. Units are d, h, m and
/// s; a bare number is hours. One sign at the front applies to everything.
#[must_use]
pub fn parse_shift(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, body) = text
        .strip_prefix('-')
        .map_or_else(|| (1, text.strip_prefix('+').unwrap_or(text)), |body| (-1, body));
    let add = |total: i64, token| total.checked_add(token_seconds(token)?);
    let total = body.split_whitespace().try_fold(0, add)?;
    (!body.trim().is_empty()).then_some(sign * total)
}

fn token_seconds(token: &str) -> Option<i64> {
    let (number, scale) = number_and_unit(token);
    let value: f64 = number.replace(',', ".").parse().ok()?;
    let seconds = (value * f64::from(scale)).round();
    (seconds.is_finite() && seconds.abs() < 1e12).then(|| whole(seconds))
}

/// The number before a unit of days, hours, minutes or seconds, and the
/// seconds in that unit; hours when no unit is given.
fn number_and_unit(token: &str) -> (&str, i32) {
    const UNITS: [(char, i32); 4] = [('d', 86_400), ('h', 3_600), ('m', 60), ('s', 1)];
    let unit = |&(letter, scale): &(char, i32)| {
        token.strip_suffix(|c: char| c.to_ascii_lowercase() == letter).map(|number| (number, scale))
    };
    UNITS.iter().find_map(unit).unwrap_or((token, 3_600))
}

fn whole(seconds: f64) -> i64 {
    i64::saturating_from(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<String> {
        parse(text).map(|t| t.to_string())
    }

    #[test]
    fn typed_and_written_times_are_understood() {
        let ten = Some("2024-03-01 10:00:00".to_owned());
        assert_eq!(at("2024-03-01 10:00"), ten);
        assert_eq!(at("2024:03:01 10:00:00"), ten);
        assert_eq!(at("2024-03-01T10:00:00+02:00"), ten);
        assert_eq!(at("2024-03-01T10:00:00.250Z"), ten);
        assert_eq!(at("2024-03-01T10:00:00-05:00"), ten);
        assert_eq!(at("2024-3-1 10"), ten);
        assert_eq!(at("2024/03/01"), Some("2024-03-01 00:00:00".to_owned()));
        for nonsense in ["", "yesterday", "2024-13-01", "2024-03", "2024-03-01 1:2:3:4"] {
            assert_eq!(at(nonsense), None, "{nonsense}");
        }
        for short in ["12/6/15", "6/12/15", "15.6.12", "1/2/03"] {
            assert_eq!(said(short), None, "{short} may be any of three dates");
        }
    }

    #[test]
    fn shifts_add_up_their_units() {
        assert_eq!(parse_shift("+2h"), Some(7_200));
        assert_eq!(parse_shift("-1d 30m"), Some(-88_200));
        assert_eq!(parse_shift("90s"), Some(90));
        assert_eq!(parse_shift("1,5"), Some(5_400));
        for nonsense in ["", "+", "two hours", "1x", "1e30d"] {
            assert_eq!(parse_shift(nonsense), None, "{nonsense}");
        }
    }
}
