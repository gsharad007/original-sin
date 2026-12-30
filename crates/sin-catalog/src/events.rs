//! Events: runs of photos taken close together, such as a day out, a party
//! or a wedding, found from the photos' times alone.

use std::collections::BTreeMap;

use rayon::prelude::*;
use time::{Date, OffsetDateTime};

use crate::entry::Entry;
use crate::timeline::Taken;

/// A gap longer than this between one photo and the next starts a new event.
pub const GAP_SECONDS: i64 = 8 * 3_600;
/// A run with fewer photos than this is not an event.
pub const FEWEST: usize = 5;

const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Photos taken from `first` to `last`, in seconds by the photos' own clocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// The first photo's time.
    pub first: i64,
    /// The last photo's time.
    pub last: i64,
    /// How many photos were taken within it.
    pub count: usize,
    /// The town most of its placed photos were taken in, once places are named.
    pub town: Option<String>,
}

impl Event {
    /// Whether a photo taken at `moment` falls within it.
    #[must_use]
    pub const fn holds(&self, moment: i64) -> bool {
        self.first <= moment && moment <= self.last
    }

    /// The year it started.
    #[must_use]
    pub fn year(&self) -> i32 {
        day(self.first).year()
    }

    /// Its days without the year, unless it spans two: `3 May`, `3-5 May`,
    /// `30 Apr - 2 May`, `28 Dec 2023 - 2 Jan 2024`, each `-` an en dash.
    #[must_use]
    pub fn days(&self) -> String {
        days(self.first, self.last)
    }

    /// Its days with the year: `3-5 May 2023`, the `-` an en dash.
    #[must_use]
    pub fn title(&self) -> String {
        title(self.first, self.last)
    }
}

/// The days from one second to another, as [`Event::days`] says them.
pub(crate) fn days(first: i64, last: i64) -> String {
    let (start, end) = (day(first), day(last));
    let short = |date: Date| format!("{} {}", date.day(), month(date));
    let long = |date: Date| format!("{} {}", short(date), date.year());
    if start == end {
        short(start)
    } else if start.year() != end.year() {
        format!("{} \u{2013} {}", long(start), long(end))
    } else if start.month() == end.month() {
        format!("{}\u{2013}{}", start.day(), short(end))
    } else {
        format!("{} \u{2013} {}", short(start), short(end))
    }
}

/// The days from one second to another with the year, as
/// [`Event::title`] says them.
pub(crate) fn title(first: i64, last: i64) -> String {
    let days = days(first, last);
    if day(first).year() == day(last).year() {
        format!("{days} {}", day(first).year())
    } else {
        days
    }
}

/// The events among photos taken at these times, oldest first.
pub(crate) fn find(entries: &[Entry], taken: &[Taken]) -> Vec<Event> {
    let runs = taken.chunk_by(|(before, _), (after, _)| after - before <= GAP_SECONDS);
    let runs: Vec<&[Taken]> = runs.filter(|run| run.len() >= FEWEST).collect();
    runs.par_iter().with_min_len(FEWEST).map(|run| event(entries, run)).collect()
}

fn event(entries: &[Entry], run: &[Taken]) -> Event {
    let mut towns: BTreeMap<&str, usize> = BTreeMap::new();
    let town = |at: usize| Some(entries.get(at)?.place_name.as_ref()?.city.as_str());
    for town in run.iter().filter_map(|(_, at)| town(*at)) {
        *towns.entry(town).or_default() += 1;
    }
    let most = towns.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)));
    Event {
        first: run.first().map_or(0, |(at, _)| *at),
        last: run.last().map_or(0, |(at, _)| *at),
        count: run.len(),
        town: most.map(|(town, _)| town.to_owned()),
    }
}

pub(crate) fn day(seconds: i64) -> Date {
    OffsetDateTime::from_unix_timestamp(seconds).map_or(Date::MIN, OffsetDateTime::date)
}

fn month(date: Date) -> &'static str {
    let at = usize::from(u8::from(date.month())).saturating_sub(1);
    MONTHS.get(at).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {

    use sin_core::UtcSecond;

    use super::*;
    use crate::entry::PlaceName;
    use crate::testing::taken_at;
    use crate::timeline;

    const HOUR: i64 = 3_600;
    /// 2023-05-03 09:00 by the camera's clock.
    const MORNING: i64 = 1_683_104_400;

    fn photo(at: i64, town: Option<&str>) -> Entry {
        let mut entry = taken_at(at);
        entry.place_name =
            town.map(|city| PlaceName { city: city.into(), country: "France".into() }.into());
        entry
    }

    fn found(entries: &[Entry]) -> Vec<Event> {
        find(entries, &timeline::of(entries))
    }

    fn run(from: i64, count: i64, apart: i64) -> Vec<Entry> {
        (0..count).map(|n| photo(from + n * apart, None)).collect()
    }

    fn span(first: i64, last: i64) -> Event {
        Event { first, last, count: FEWEST, town: None }
    }

    #[test]
    fn a_long_gap_starts_a_new_event() {
        let mut entries = run(MORNING, 5, HOUR);
        entries.extend(run(MORNING + 4 * HOUR + GAP_SECONDS + 1, 6, 60));
        entries.reverse();
        let found = found(&entries);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].first, found[0].last, found[0].count),
            (MORNING, MORNING + 4 * HOUR, 5)
        );
        assert_eq!(found[1].count, 6);
        assert!(found[0].holds(MORNING + HOUR) && !found[0].holds(MORNING + 5 * HOUR));
    }

    #[test]
    fn a_gap_no_longer_than_the_limit_keeps_one_event() {
        let entries = run(MORNING, 5, GAP_SECONDS);
        assert_eq!(found(&entries).len(), 1);
    }

    #[test]
    fn small_runs_and_undated_photos_make_no_event() {
        let mut entries = run(MORNING, 4, 60);
        let mut undated = photo(0, None);
        undated.facts.local = None;
        undated.facts.modified = Some(UtcSecond::from_unix(MORNING + 300));
        entries.push(undated);
        assert_eq!(found(&entries), Vec::<Event>::new());
        assert_eq!(found(&[]), Vec::<Event>::new());
    }

    #[test]
    fn photos_with_only_a_universal_time_still_count() {
        let mut entries = run(MORNING, 4, 60);
        let mut takeout = photo(0, None);
        takeout.facts.local = None;
        takeout.facts.utc = Some(UtcSecond::from_unix(MORNING + 300));
        entries.push(takeout);
        assert_eq!(found(&entries).first().map(|e| e.count), Some(5));
    }

    #[test]
    fn an_event_is_named_after_the_town_most_of_it_was_in() {
        let towns = [Some("Nice"), Some("Paris"), Some("Paris"), None, Some("Nice"), Some("Lyon")];
        let entries: Vec<Entry> =
            (MORNING..).zip(towns).map(|(at, town)| photo(at, town)).collect();
        assert_eq!(found(&entries)[0].town.as_deref(), Some("Nice"));
        assert_eq!(found(&run(MORNING, 5, 1))[0].town, None);
    }

    #[test]
    fn days_are_written_as_briefly_as_they_can_be() {
        let day = 24 * HOUR;
        assert_eq!(span(MORNING, MORNING + HOUR).days(), "3 May");
        assert_eq!(span(MORNING, MORNING + 2 * day).title(), "3\u{2013}5 May 2023");
        assert_eq!(span(MORNING - 3 * day, MORNING).days(), "30 Apr \u{2013} 3 May");
        let new_year = 1_703_754_000;
        let across = span(new_year, new_year + 5 * day);
        assert_eq!(across.days(), "28 Dec 2023 \u{2013} 2 Jan 2024");
        assert_eq!(across.title(), across.days());
        assert_eq!(across.year(), 2023);
    }
}
