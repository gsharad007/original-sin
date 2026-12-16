//! Dates and times the user types or another tool wrote: `2024-03-01 10:00`,
//! `2024:03:01 10:00:00`, `2024-03-01T10:00:00+02:00`, and shifts such as
//! `+2h`, `-1d 30m`.

use sin_core::LocalSecond;

/// A wall-clock time. The date is required; a missing time means midnight,
/// missing seconds mean zero, and a time zone or fraction is ignored.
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
    if parts.len() > 3 {
        return None;
    }
    parts.resize(3, "00");
    let padded = format!(
        "{year:0>4}:{month:0>2}:{day:0>2} {:0>2}:{:0>2}:{:0>2}",
        parts[0], parts[1], parts[2]
    );
    LocalSecond::parse_exif(&padded)
}

/// How XMP writes a time: `2024-03-01T10:00:00`.
#[must_use]
pub fn xmp_text(when: LocalSecond) -> String {
    when.to_string().replace(' ', "T")
}

/// Seconds in a shift like `+2h`, `-1d 30m` or `90s`. Units are d, h, m and
/// s; a bare number is hours. One sign at the front applies to everything.
#[must_use]
pub fn parse_shift(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, body) = match text.chars().next()? {
        '-' => (-1, &text[1..]),
        '+' => (1, &text[1..]),
        _ => (1, text),
    };
    let mut total = 0_i64;
    for token in body.split_whitespace() {
        total = total.checked_add(token_seconds(token)?)?;
    }
    (!body.trim().is_empty()).then_some(sign * total)
}

fn token_seconds(token: &str) -> Option<i64> {
    let unit = token.chars().last()?;
    let (number, scale) = match unit.to_ascii_lowercase() {
        'd' => (&token[..token.len() - 1], 86_400),
        'h' => (&token[..token.len() - 1], 3_600),
        'm' => (&token[..token.len() - 1], 60),
        's' => (&token[..token.len() - 1], 1),
        _ => (token, 3_600),
    };
    let value: f64 = number.replace(',', ".").parse().ok()?;
    let seconds = (value * f64::from(scale)).round();
    (seconds.is_finite() && seconds.abs() < 1e12).then(|| whole(seconds))
}

#[expect(clippy::cast_possible_truncation, reason = "checked to be far inside i64")]
const fn whole(seconds: f64) -> i64 {
    seconds as i64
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
        let when = parse("2024-03-01 10:00").expect("time");
        assert_eq!(xmp_text(when), "2024-03-01T10:00:00");
        assert_eq!(parse(&xmp_text(when)), Some(when));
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
