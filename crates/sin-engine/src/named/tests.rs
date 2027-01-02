use jiff::tz::Offset;
use sin_core::{ContentHash, Dated, Google, MediaKind};

use super::*;

/// Universal time is two hours behind here.
const HERE: i64 = 2 * 3600;

fn second(text: &str) -> i64 {
    LocalSecond::parse_exif(text).expect("a time").unix()
}

fn file(path: &str) -> Facts {
    let modified = Some(UtcSecond::from_unix(second("2026:08:01 10:10:10")));
    let content = ContentHash::from_bytes([1; 32]);
    Facts { modified, ..Facts::bare(path.into(), MediaKind::Photo, content) }
}

fn settled(fact: Facts) -> Facts {
    let mut facts = [fact];
    settle(&mut facts, &TimeZone::fixed(Offset::constant(2)));
    let [fact] = facts;
    fact
}

/// The clock and the universal time a file is given by its name.
fn by_name(path: &str) -> Option<(i64, i64)> {
    let fact = settled(file(path));
    let named = fact.named?.unix();
    assert!(fact.clock_guessed && fact.dated() == Dated::Name, "{path}");
    Some((fact.local?.unix(), named))
}

#[test]
fn a_file_that_nothing_dates_is_dated_by_its_name() {
    let then = second("2019:08:12 10:11:12");
    let clock = Some((then, then - HERE));
    assert_eq!(by_name("IMG_20190812_101112.jpg"), clock);
    assert_eq!(by_name("Photos from 2019/IMG_20190812_101112.jpg"), clock);
    assert_eq!(by_name("PXL_20190812_101112123.MP.jpg"), Some((then + HERE, then)));
    let noon = second("2019:08:16 12:00:00");
    assert_eq!(by_name("IMG-20190816-WA0001.jpg"), Some((noon, noon - HERE)));
}

#[test]
fn a_name_that_cannot_be_right_dates_nothing() {
    assert_eq!(by_name("IMG_20260803_101112.jpg"), None, "after it was last changed");
    assert!(by_name("IMG_20260802_101112.jpg").is_some(), "by another clock");
    assert_eq!(by_name("Photos from 2018/IMG_20190812_101112.jpg"), None);
    assert_eq!(by_name("IMG_4488.jpg"), None);
}

#[test]
fn a_file_changed_on_the_day_in_its_name_keeps_that_time() {
    let evening = Some(UtcSecond::from_unix(second("2019:08:16 21:30:00")));
    let named = |name: &str| settled(Facts { modified: evening, ..file(name) });
    assert_eq!(named("IMG-20190816-WA0001.jpg").dated(), Dated::Changed);
    assert_eq!(named("IMG-20190817-WA0001.jpg").dated(), Dated::Name, "the day after here");
    assert_eq!(named("IMG_20190816_101112.jpg").dated(), Dated::Name);
}

#[test]
fn the_day_of_an_export_dates_no_photo_of_an_earlier_year() {
    let dated = |path: &str| settled(file(path)).dated();
    assert_eq!(dated("Photos from 2019/a.jpg"), Dated::Unknown);
    assert_eq!(dated("Photos from 2026/a.jpg"), Dated::Changed);
    assert_eq!(dated("DCIM/a.jpg"), Dated::Changed);
}

#[test]
fn googles_time_is_put_on_the_clock_in_the_name() {
    let clock = second("2019:09:20 23:55:01");
    let shown = |offset: i64, name: &str| {
        let taken = Some(UtcSecond::from_unix(clock - offset));
        let google = Some(Box::new(Google { taken, ..Google::default() }));
        let guess = Some(LocalSecond::from_unix(1));
        let told = Facts { google, local: guess, clock_guessed: true, ..file(name) };
        let fact = settled(told);
        assert!(fact.named.is_none() && fact.dated() == Dated::Google);
        fact.local.map(LocalSecond::unix)
    };
    let name = "Screenshot_20190920-235501.png";
    for offset in [-7 * 3600, 5 * 3600 + 1800, 3603, -3605, QUARTER - 5, WIDEST, -WIDEST - 5] {
        assert_eq!(shown(offset, name), Some(clock), "{offset}");
    }
    for offset in [0, 5, 3606, -3606, 440, WIDEST + QUARTER, -WIDEST - QUARTER] {
        assert_eq!(shown(offset, name), Some(1), "{offset} is of no clock");
    }
    assert_eq!(shown(-3600, "PXL_20190920_235501123.jpg"), Some(1));
    assert_eq!(shown(-12 * 3600, "IMG-20190920-WA0001.jpg"), Some(1));
}

#[test]
fn times_out_of_all_bounds_date_nothing() {
    for far in [i64::MIN, i64::MAX] {
        let far = Some(UtcSecond::from_unix(far));
        let name = "IMG_20190812_101112.jpg";
        assert_eq!(settled(Facts { utc: far, modified: far, ..file(name) }).local, None);
        drop(settled(Facts { modified: far, ..file(name) }));
        drop(settled(Facts { modified: far, ..file("IMG-20190812-WA0001.jpg") }));
        drop(settled(Facts { modified: far, ..file("Photos from 2019/a.jpg") }));
    }
}

#[test]
fn a_file_that_says_its_own_time_keeps_it() {
    let own = Some(LocalSecond::from_unix(7));
    let fact = settled(Facts { local: own, ..file("IMG_20190812_101112.jpg") });
    assert_eq!((fact.local, fact.named, fact.dated()), (own, None, Dated::Itself));
}
