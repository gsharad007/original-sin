use proptest::prelude::*;

use super::*;

fn at(text: &str) -> LocalSecond {
    LocalSecond::parse_exif(text).expect("a time")
}

#[test]
fn names_that_give_the_second_are_understood() {
    for (stem, then) in [
        ("IMG_20190509_154733", "2019:05:09 15:47:33"),
        ("IMG_20190221_112112042_BURST000_COVER_TOP", "2019:02:21 11:21:12"),
        ("VID_20190818_101112", "2019:08:18 10:11:12"),
        ("Screenshot_20190919-053857_Camera", "2019:09:19 05:38:57"),
        ("Screenshot_2019-04-16-11-19-37-232_com.google.a", "2019:04:16 11:19:37"),
        ("signal-2020-10-26-163832", "2020:10:26 16:38:32"),
        ("00004XTR_00004_BURST20190216172030", "2019:02:16 17:20:30"),
        ("201801261147521000", "2018:01:26 11:47:52"),
        ("2016_01_30_11_49_15", "2016:01:30 11:49:15"),
        ("2019-08-17 10.11.12", "2019:08:17 10:11:12"),
        ("20190817T101112Z", "2019:08:17 10:11:12"),
        ("WhatsApp Image 2019-08-19 at 10.11.12", "2019:08:19 10:11:12"),
        ("12 of 30_20190817_000000", "2019:08:17 00:00:00"),
    ] {
        assert_eq!(Named::by(stem), Some(Named::At(at(then))), "{stem}");
    }
}

#[test]
fn names_in_universal_time_are_told_apart() {
    let universal = |text: &str| Some(Named::Universal(UtcSecond::from_unix(at(text).unix())));
    assert_eq!(Named::by("PXL_20210101_061500123.MP"), universal("2021:01:01 06:15:00"));
    assert_eq!(Named::by("FB_IMG_1565604672999"), universal("2019:08:12 10:11:12"));
    assert_eq!(Named::by("mmexport1565604672000"), universal("2019:08:12 10:11:12"));
    for other in ["FB_IMG_15656046720", "FB_IMG_15656046720001", "FB_IMG_x", "1565604672000"] {
        assert_eq!(Named::by(other), None, "{other}");
    }
}

#[test]
fn names_that_give_only_the_day_are_of_its_noon() {
    for stem in [
        "IMG-20190816-WA0001",
        "2019-08-16",
        "2019.08.16 beach",
        "Scan 2019_08_16_7",
        "20190816_1011",
        "20190816_251112",
        "Screen Shot 2019-08-16 at 11.12.13 PM",
        "Screen Shot 2019-08-16 at 11.12.13\u{202f}AM",
    ] {
        assert_eq!(Named::by(stem), Some(Named::On(at("2019:08:16 12:00:00"))), "{stem}");
    }
}

#[test]
fn other_numbers_are_no_dates() {
    for stem in [
        "IMG_4488",
        "20191301",
        "20190230",
        "2019-08",
        "2019-8-16",
        "2019-08_16",
        "18990816",
        "21000816",
        "120190816",
        "201908161",
        "20190816101",
        "2019-08-161",
        "DSC00012",
        "",
        "\u{7de8}2019",
    ] {
        assert_eq!(Named::by(stem), None, "{stem}");
    }
}

proptest! {
    #[test]
    fn any_name_at_all_is_read_and_a_date_in_it_found(
        (before, after) in ("\\PC{0,9}[^0-9]", "[^0-9]\\PC{0,9}"),
        (year, month, day) in (1900..2100_u32, 1..=12_u32, 1..=28_u32),
    ) {
        let found = Named::by(&format!("{before}{year}{month:02}{day:02}{after}"));
        prop_assert!(found.is_some(), "{found:?}");
    }
}
